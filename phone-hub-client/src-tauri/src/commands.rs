use crate::rpc_client::{AHT20Data, RpcClient};
use crate::serial::{PortInfo, SerialManager};
use anyhow::Result;
use std::sync::Arc;
use tauri::State;
use tokio::sync::Mutex;

/// Application state containing the serial manager and RPC client
pub struct AppState {
    pub serial: Arc<SerialManager>,
    pub rpc: Arc<Mutex<Option<RpcClient>>>,
}

impl AppState {
    pub fn new(serial: Arc<SerialManager>) -> Self {
        Self {
            serial,
            rpc: Arc::new(Mutex::new(None)),
        }
    }
}

/// Expected USB descriptor values for Phone Hub devices
const EXPECTED_MANUFACTURER: &str = "ovo-tim";
const EXPECTED_PRODUCT: &str = "Phone Hub v1";

/// List available serial ports (filtered to only show Phone Hub devices)
#[tauri::command]
pub async fn list_ports(state: State<'_, AppState>) -> Result<Vec<PortInfo>, String> {
    let all_ports = state
        .serial
        .list_ports()
        .await
        .map_err(|e| format!("Failed to list ports: {}", e))?;

    // Filter to only include our Phone Hub devices by manufacturer and product
    let hub_ports: Vec<PortInfo> = all_ports
        .into_iter()
        .filter(|port| {
            let is_usb = port
                .port_type
                .as_deref()
                .map(|t| t.to_lowercase().contains("usb"))
                .unwrap_or(false);
            let manufacturer_match = port
                .manufacturer
                .as_deref()
                .map(|m| m == EXPECTED_MANUFACTURER)
                .unwrap_or(false);
            let product_match = port
                .product
                .as_deref()
                .map(|p| p == EXPECTED_PRODUCT)
                .unwrap_or(false);
            is_usb && manufacturer_match && product_match
        })
        .collect();

    Ok(hub_ports)
}

/// Connect to a serial port and verify device identity via handshake
#[tauri::command]
pub async fn connect(port: String, state: State<'_, AppState>) -> Result<(), String> {
    state
        .serial
        .connect(port)
        .await
        .map_err(|e| format!("Failed to connect: {}", e))?;

    // Create RPC client
    let rpc_client = RpcClient::new(state.serial.clone());

    // Perform handshake to verify this is our device
    match rpc_client.handshake().await {
        Ok((manufacturer, product)) => {
            if manufacturer != EXPECTED_MANUFACTURER || product != EXPECTED_PRODUCT {
                // Not our device — disconnect and report
                let _ = state.serial.disconnect().await;
                return Err(format!(
                    "Device identity mismatch: expected {}/{}, got {}/{}",
                    EXPECTED_MANUFACTURER, EXPECTED_PRODUCT, manufacturer, product
                ));
            }
        }
        Err(e) => {
            // Handshake failed — disconnect and report
            let _ = state.serial.disconnect().await;
            return Err(format!("Handshake failed: {}. Not a Phone Hub device?", e));
        }
    }

    *state.rpc.lock().await = Some(rpc_client);

    Ok(())
}

/// Disconnect from the current port
#[tauri::command]
pub async fn disconnect(state: State<'_, AppState>) -> Result<(), String> {
    // Clear RPC client first
    *state.rpc.lock().await = None;

    // Then disconnect and release the serial port
    state
        .serial
        .disconnect()
        .await
        .map_err(|e| format!("Failed to disconnect: {}", e))?;

    Ok(())
}

/// Get the currently connected port
#[tauri::command]
pub async fn get_connected_port(state: State<'_, AppState>) -> Result<Option<String>, String> {
    Ok(state.serial.current_port().await)
}

/// Check if the device is still connected and responding
#[tauri::command]
pub async fn check_connection(state: State<'_, AppState>) -> Result<bool, String> {
    // First check if we have a port open
    if !state.serial.is_connected().await {
        return Ok(false);
    }

    // Use try_lock: if another operation (e.g. read_aht20) is in progress,
    // skip this health check rather than queuing behind it. The device is
    // clearly still alive if the user is actively talking to it.
    let rpc = match state.rpc.try_lock() {
        Ok(guard) => guard,
        Err(_) => return Ok(true), // busy = still connected
    };

    if let Some(client) = rpc.as_ref() {
        // Use handshake as health check - it's fast and won't leave stale
        // responses in the buffer (unlike I2C scan which can timeout)
        match client.try_handshake().await {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    } else {
        Ok(false)
    }
}

/// Write data to an I2C device
#[tauri::command]
pub async fn i2c_write(
    addr: u8,
    register: u8,
    data: Vec<u8>,
    state: State<'_, AppState>,
) -> Result<u8, String> {
    let rpc = state.rpc.lock().await;
    let client = rpc
        .as_ref()
        .ok_or_else(|| "Not connected to device".to_string())?;

    let response = client
        .i2c_write(addr, register, &data)
        .await
        .map_err(|e| format!("I2C write failed: {}", e))?;

    Ok(response.bytes_written)
}

/// Read data from an I2C device
#[tauri::command]
pub async fn i2c_read(
    addr: u8,
    register: u8,
    length: u8,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    let rpc = state.rpc.lock().await;
    let client = rpc
        .as_ref()
        .ok_or_else(|| "Not connected to device".to_string())?;

    client
        .i2c_read(addr, register, length)
        .await
        .map_err(|e| format!("I2C read failed: {}", e))
}

/// Read temperature and humidity from AHT20 sensor
#[tauri::command]
pub async fn read_aht20(state: State<'_, AppState>) -> Result<AHT20Data, String> {
    let rpc = state.rpc.lock().await;
    let client = rpc
        .as_ref()
        .ok_or_else(|| "Not connected to device".to_string())?;

    client
        .read_aht20()
        .await
        .map_err(|e| format!("Failed to read AHT20: {}", e))
}

/// Scan the I2C bus for devices
///
/// This scans the standard 7-bit I2C address range commonly used by devices
/// (0x03–0x77) and returns the list of addresses that acknowledged.
#[tauri::command]
pub async fn i2c_scan(state: State<'_, AppState>) -> Result<Vec<u8>, String> {
    let rpc = state.rpc.lock().await;
    let client = rpc
        .as_ref()
        .ok_or_else(|| "Not connected to device".to_string())?;

    // Use a conservative default scan range that skips reserved addresses
    // at the very low and high ends, but still covers typical devices.
    client
        .scan_i2c_devices(0x03, 0x77)
        .await
        .map_err(|e| format!("I2C scan failed: {}", e))
}

/// Write data to UART
#[tauri::command]
pub async fn uart_write(
    data: Vec<u8>,
    state: State<'_, AppState>,
) -> Result<u8, String> {
    let rpc = state.rpc.lock().await;
    let client = rpc
        .as_ref()
        .ok_or_else(|| "Not connected to device".to_string())?;

    let response = client
        .uart_write(&data)
        .await
        .map_err(|e| format!("UART write failed: {}", e))?;

    Ok(response.bytes_written)
}

/// Read data from UART
#[tauri::command]
pub async fn uart_read(
    max_length: u8,
    timeout_ms: u16,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    let rpc = state.rpc.lock().await;
    let client = rpc
        .as_ref()
        .ok_or_else(|| "Not connected to device".to_string())?;

    client
        .uart_read(max_length, timeout_ms)
        .await
        .map_err(|e| format!("UART read failed: {}", e))
}
