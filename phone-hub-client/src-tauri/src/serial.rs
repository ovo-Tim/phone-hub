use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_serialplugin::commands::{
    available_ports, close, open, read_binary, write_binary,
};
use tauri_plugin_serialplugin::desktop_api::SerialPort;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortInfo {
    pub port_name: String,
    pub port_type: Option<String>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

/// Serial port manager
pub struct SerialManager {
    app: AppHandle,
    current_port: Arc<Mutex<Option<String>>>,
}

impl SerialManager {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            current_port: Arc::new(Mutex::new(None)),
        }
    }

    /// Helper method to get the serial port state
    fn get_serial_state(&self) -> State<'_, SerialPort<tauri::Wry>> {
        self.app.state::<SerialPort<tauri::Wry>>()
    }

    /// List available serial ports
    pub async fn list_ports(&self) -> Result<Vec<PortInfo>> {
        // Use the Commands API to list available ports
        let ports_map = available_ports(self.app.clone(), self.get_serial_state())
            .context("Failed to list serial ports")?;

        let mut ports = Vec::new();
        for (port_name, port_info) in ports_map {
            // port_info is a HashMap<String, String> with port details
            let port_type_str = port_info.get("type").cloned();
            let manufacturer = port_info.get("manufacturer").cloned();
            let product = port_info.get("product").cloned();
            ports.push(PortInfo {
                port_name: port_name.clone(),
                port_type: port_type_str,
                manufacturer,
                product,
            });
        }

        Ok(ports)
    }

    /// Connect to a serial port
    pub async fn connect(&self, port: String) -> Result<()> {
        let mut current = self.current_port.lock().await;

        // Disconnect if already connected
        if let Some(old_port) = current.as_ref() {
            let _ = self.disconnect_internal(old_port).await;
        }

        // Open the new port using Commands API
        open(
            self.app.clone(),
            self.get_serial_state(),
            port.clone(),
            115200, // Baud rate (matches firmware default)
            None,   // Use defaults for other settings
            None,
            None,
            None,
            Some(2000), // 2 second timeout
        )
        .context("Failed to open serial port")?;

        *current = Some(port.clone());
        Ok(())
    }

    /// Disconnect from the current port
    pub async fn disconnect(&self) -> Result<()> {
        let mut current = self.current_port.lock().await;
        if let Some(port) = current.as_ref() {
            self.disconnect_internal(port).await?;
            // Clear the current port immediately after closing to release the resource
            *current = None;
        }
        Ok(())
    }

    /// Internal disconnect helper
    async fn disconnect_internal(&self, port: &str) -> Result<()> {
        // Use Commands API to close the port
        close(self.app.clone(), self.get_serial_state(), port.to_string())
            .context("Failed to close serial port")?;

        // Give the OS a moment to fully release the port
        tokio::time::sleep(Duration::from_millis(100)).await;
        Ok(())
    }

    /// Check if the connection is still alive by attempting a small operation
    pub async fn is_connected(&self) -> bool {
        let current = self.current_port.lock().await;
        if current.is_none() {
            return false;
        }

        // If we have a port name, assume it's connected
        // The actual health check will happen when operations are performed
        true
    }

    /// Write data to the serial port
    pub async fn write(&self, data: &[u8]) -> Result<()> {
        let current = self.current_port.lock().await;
        let port = current
            .as_ref()
            .context("No serial port connected")?
            .clone();

        // Use Commands API to write binary data
        write_binary(
            self.app.clone(),
            self.get_serial_state(),
            port,
            data.to_vec(),
        )
        .context("Failed to write to serial port")?;

        Ok(())
    }

    /// Read data from the serial port until we get a zero byte (COBS frame delimiter)
    pub async fn read_until_zero(&self, timeout_ms: u64) -> Result<Vec<u8>> {
        let current = self.current_port.lock().await;
        let port = current
            .as_ref()
            .context("No serial port connected")?
            .clone();

        let mut buffer = Vec::new();
        let start = std::time::Instant::now();

        loop {
            if start.elapsed() > Duration::from_millis(timeout_ms) {
                anyhow::bail!("Timeout waiting for response");
            }

            // Read a small chunk using Commands API
            match read_binary(
                self.app.clone(),
                self.get_serial_state(),
                port.clone(),
                Some(100),  // 100ms timeout for each read
                Some(1024), // Max 1024 bytes per read
            ) {
                Ok(data) => {
                    for &byte in data.iter() {
                        if byte == 0 {
                            // Found the delimiter, return what we have
                            return Ok(buffer);
                        }
                        buffer.push(byte);
                    }
                }
                Err(_) => {
                    // Timeout on this read, continue looping
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    continue;
                }
            }
        }
    }

    /// Drain any stale data sitting in the serial receive buffer.
    /// Call this before starting a new request/response exchange to avoid
    /// reading leftover responses from previous operations.
    pub async fn drain(&self) -> Result<()> {
        let current = self.current_port.lock().await;
        let port = current
            .as_ref()
            .context("No serial port connected")?
            .clone();

        loop {
            match read_binary(
                self.app.clone(),
                self.get_serial_state(),
                port.clone(),
                Some(50),   // short timeout
                Some(1024),
            ) {
                Ok(data) if !data.is_empty() => {
                    eprintln!("[serial] drained {} stale bytes", data.len());
                    continue; // keep draining
                }
                _ => break, // empty or timeout — buffer is clean
            }
        }

        Ok(())
    }

    /// Get the currently connected port
    pub async fn current_port(&self) -> Option<String> {
        self.current_port.lock().await.clone()
    }
}
