use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::protocol::*;
use crate::serial::SerialManager;

/// RPC client for communicating with the Phone Hub device
pub struct RpcClient {
    serial: Arc<SerialManager>,
}

impl RpcClient {
    pub fn new(serial: Arc<SerialManager>) -> Self {
        Self { serial }
    }

    /// Write data to an I2C device
    pub async fn i2c_write(&self, addr: u8, register: u8, data: &[u8]) -> Result<I2cWriteResponse> {
        // Create the request message
        let message = create_i2c_write_message(addr, register, data)
            .context("Failed to create I2C write message")?;

        // Send the message
        self.serial
            .write(&message)
            .await
            .context("Failed to send I2C write message")?;

        // Read the response
        let mut response_data = self
            .serial
            .read_until_zero(2000)
            .await
            .context("Failed to read I2C write response")?;

        // Decode the response
        let (key, _seq_no, body) =
            decode_response(&mut response_data).context("Failed to decode response")?;

        // Verify the key matches
        if key != I2C_WRITE_KEY {
            anyhow::bail!(
                "Response key mismatch: expected 0x{:016x}, got 0x{:016x}",
                I2C_WRITE_KEY,
                key
            );
        }

        // Decode the response body.
        //
        // This may contain an MCU-provided `WireError`, which we want to
        // surface directly to the frontend instead of wrapping it in extra
        // context that would hide the actual MCU error message.
        decode_i2c_write_response(&body)
    }

    /// Read data from an I2C device
    pub async fn i2c_read(&self, addr: u8, register: u8, length: u8) -> Result<Vec<u8>> {
        // Create the request message
        let message = create_i2c_read_message(addr, register, length)
            .context("Failed to create I2C read message")?;

        // Send the message
        self.serial
            .write(&message)
            .await
            .context("Failed to send I2C read message")?;

        // Read the response
        let mut response_data = self
            .serial
            .read_until_zero(2000)
            .await
            .context("Failed to read I2C read response")?;

        // Decode the response
        let (key, _seq_no, body) =
            decode_response(&mut response_data).context("Failed to decode response")?;

        // Verify the key matches
        if key != I2C_READ_KEY {
            anyhow::bail!(
                "Response key mismatch: expected 0x{:016x}, got 0x{:016x}",
                I2C_READ_KEY,
                key
            );
        }

        // Decode the response body.
        //
        // This may contain an MCU-provided `WireError`, which we want to
        // surface directly to the frontend.
        decode_i2c_read_response(&body)
    }

    /// Scan a range of I2C addresses and return detected device addresses
    pub async fn scan_i2c_devices(&self, start_addr: u8, end_addr: u8) -> Result<Vec<u8>> {
        // Create the request message
        let message = create_i2c_scan_message(start_addr, end_addr)
            .context("Failed to create I2C scan message")?;

        // Send the message
        self.serial
            .write(&message)
            .await
            .context("Failed to send I2C scan message")?;

        // Read the response
        let mut response_data = self
            .serial
            .read_until_zero(5000)
            .await
            .context("Failed to read I2C scan response")?;

        // Decode the response
        let (key, _seq_no, body) =
            decode_response(&mut response_data).context("Failed to decode response")?;

        // Verify the key matches
        if key != I2C_SCAN_KEY {
            anyhow::bail!(
                "Response key mismatch: expected 0x{:016x}, got 0x{:016x}",
                I2C_SCAN_KEY,
                key
            );
        }

        // Decode the response body (may be either success or MCU `WireError`)
        decode_i2c_scan_response(&body)
    }

    /// Perform a handshake with the device, returning (manufacturer, product).
    /// Retries a few times since the firmware may not be ready immediately
    /// after the serial port opens.
    pub async fn handshake(&self) -> Result<(String, String)> {
        const MAX_ATTEMPTS: u32 = 3;
        const RETRY_DELAY_MS: u64 = 500;

        let mut last_err = None;

        for attempt in 1..=MAX_ATTEMPTS {
            eprintln!("[handshake] attempt {}/{}", attempt, MAX_ATTEMPTS);

            match self.try_handshake().await {
                Ok(result) => return Ok(result),
                Err(e) => {
                    eprintln!("[handshake] attempt {} failed: {}", attempt, e);
                    last_err = Some(e);
                    if attempt < MAX_ATTEMPTS {
                        tokio::time::sleep(tokio::time::Duration::from_millis(RETRY_DELAY_MS))
                            .await;
                    }
                }
            }
        }

        Err(last_err.unwrap())
    }

    /// Single handshake attempt (public so it can be used as a health check)
    pub async fn try_handshake(&self) -> Result<(String, String)> {
        // Drain any stale data left in the serial buffer (e.g. from a
        // previous health-check scan response) so we don't accidentally
        // read an old frame as our handshake response.
        let _ = self.serial.drain().await;

        let message = create_handshake_message()
            .context("Failed to create handshake message")?;

        eprintln!("[handshake] sending {} bytes: {:02x?}", message.len(), message);

        self.serial
            .write(&message)
            .await
            .context("Failed to send handshake message")?;

        let mut response_data = self
            .serial
            .read_until_zero(2000)
            .await
            .context("Failed to read handshake response")?;

        eprintln!(
            "[handshake] received {} raw bytes: {:02x?}",
            response_data.len(),
            response_data
        );

        let (key, _seq_no, body) = match decode_response(&mut response_data) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[handshake] COBS decode failed: {}", e);
                return Err(e).context("Failed to decode response");
            }
        };

        eprintln!(
            "[handshake] decoded key=0x{:016x}, body len={}, body={:02x?}",
            key,
            body.len(),
            body
        );

        if key != HANDSHAKE_KEY {
            anyhow::bail!(
                "Response key mismatch: expected 0x{:016x}, got 0x{:016x}",
                HANDSHAKE_KEY,
                key
            );
        }

        decode_handshake_response(&body)
    }

    /// Write data to UART
    pub async fn uart_write(&self, data: &[u8]) -> Result<UartWriteResponse> {
        // Create the request message
        let message = create_uart_write_message(data)
            .context("Failed to create UART write message")?;

        // Send the message
        self.serial
            .write(&message)
            .await
            .context("Failed to send UART write message")?;

        // Read the response
        let mut response_data = self
            .serial
            .read_until_zero(2000)
            .await
            .context("Failed to read UART write response")?;

        // Decode the response
        let (key, _seq_no, body) =
            decode_response(&mut response_data).context("Failed to decode response")?;

        // Verify the key matches
        if key != UART_WRITE_KEY {
            anyhow::bail!(
                "Response key mismatch: expected 0x{:016x}, got 0x{:016x}",
                UART_WRITE_KEY,
                key
            );
        }

        decode_uart_write_response(&body)
    }

    /// Read data from UART
    pub async fn uart_read(&self, max_length: u8, timeout_ms: u16) -> Result<Vec<u8>> {
        // Create the request message
        let message = create_uart_read_message(max_length, timeout_ms)
            .context("Failed to create UART read message")?;

        // Send the message
        self.serial
            .write(&message)
            .await
            .context("Failed to send UART read message")?;

        // Read the response (with longer timeout for UART read operations)
        let mut response_data = self
            .serial
            .read_until_zero((timeout_ms as u64).max(2000))
            .await
            .context("Failed to read UART read response")?;

        // Decode the response
        let (key, _seq_no, body) =
            decode_response(&mut response_data).context("Failed to decode response")?;

        // Verify the key matches
        if key != UART_READ_KEY {
            anyhow::bail!(
                "Response key mismatch: expected 0x{:016x}, got 0x{:016x}",
                UART_READ_KEY,
                key
            );
        }

        decode_uart_read_response(&body)
    }

    /// Read temperature and humidity from AHT20 sensor
    pub async fn read_aht20(&self) -> Result<AHT20Data> {
        const AHT20_ADDR: u8 = 0x38;

        // Step 1: Trigger measurement by writing command [0xAC, 0x33, 0x00]
        // AHT20 doesn't use register-based addressing. The firmware prepends
        // the "register" byte to data, so we use 0xAC as register and [0x33, 0x00]
        // as data to produce the correct byte sequence: [0xAC, 0x33, 0x00]
        self.i2c_write(AHT20_ADDR, 0xAC, &[0x33, 0x00])
            .await
            .map_err(|e| anyhow::anyhow!("Failed to trigger AHT20 measurement: {e}"))?;

        // Step 2: Wait for measurement to complete (~80ms)
        tokio::time::sleep(tokio::time::Duration::from_millis(80)).await;

        // Step 3: Read 7 bytes of data (status + 2.5 bytes humidity + 2.5 bytes temp + CRC)
        // AHT20 returns data directly without needing a register address first.
        // We need raw I2C read, but firmware uses write_read. Use a dummy read
        // via the status command (0x71) which returns 1 byte, then read remaining.
        // Actually, the firmware's i2c_read sends register first then reads,
        // which won't work for AHT20's raw read protocol.
        //
        // Workaround: Use status command 0x71 which does write_read and returns
        // the status+data if we read enough bytes.
        let data = self
            .i2c_read(AHT20_ADDR, 0x71, 7)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to read AHT20 data: {e}"))?;

        if data.len() < 7 {
            anyhow::bail!(
                "Insufficient data received from AHT20: {} bytes",
                data.len()
            );
        }

        // Step 4: Parse the data
        let status = data[0];
        let busy = (status & 0x80) != 0;

        if busy {
            anyhow::bail!("AHT20 sensor still busy");
        }

        // Extract humidity (20 bits): bytes 1, 2, upper 4 bits of 3
        let humidity_raw =
            ((data[1] as u32) << 12) | ((data[2] as u32) << 4) | ((data[3] as u32) >> 4);
        let humidity = (humidity_raw as f32 / 1048576.0) * 100.0;

        // Extract temperature (20 bits): lower 4 bits of 3, bytes 4, 5
        let temp_raw =
            (((data[3] & 0x0F) as u32) << 16) | ((data[4] as u32) << 8) | (data[5] as u32);
        let temperature = (temp_raw as f32 / 1048576.0) * 200.0 - 50.0;

        Ok(AHT20Data {
            temperature,
            humidity,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AHT20Data {
    pub temperature: f32, // in Celsius
    pub humidity: f32,    // in percent
}
