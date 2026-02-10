#![cfg_attr(not(feature = "std"), no_std)]

use serde::{Deserialize, Serialize};

// Maximum data length for I2C transactions
pub const MAX_I2C_DATA_LEN: usize = 32;

// Maximum data length for UART transactions
pub const MAX_UART_DATA_LEN: usize = 32;

// Maximum number of I2C devices that can be reported in a single scan
// This is a conservative upper bound since there are at most 112 valid
// 7-bit I2C addresses (0x08–0x77). If more than this are found, the
// response will be truncated.
pub const MAX_I2C_SCAN_RESULTS: usize = 32;

// URI paths for RPC endpoints
pub const I2C_WRITE_PATH: &str = "i2c/write";
pub const I2C_READ_PATH: &str = "i2c/read";
pub const ERROR_PATH: &str = "error";
pub const I2C_SCAN_PATH: &str = "i2c/scan";
pub const UART_WRITE_PATH: &str = "uart/write";
pub const UART_READ_PATH: &str = "uart/read";

// Maximum length of handshake string fields (manufacturer, product).
// Keep small to minimize RAM on constrained MCUs.
pub const MAX_HANDSHAKE_STR_LEN: usize = 16;

// Pre-computed keys for RPC endpoints
// These should be stable across firmware/host
pub const I2C_WRITE_KEY: u64 = 0x8f3a7c2b1e5d4a90;
pub const I2C_READ_KEY: u64 = 0x7e2c9b4f3a1d6c80;
pub const I2C_SCAN_KEY: u64 = 0x6d1e8a5c4b2f7d10;
pub const HANDSHAKE_KEY: u64 = 0x5c0d9e3f2a4b8c70;
pub const UART_WRITE_KEY: u64 = 0x4b1c8d2e3f5a7690;
pub const UART_READ_KEY: u64 = 0x3a0b7c1d2e4f5680;

/// Request to write data to an I2C device
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct I2cWrite {
    /// I2C device address (7-bit address)
    pub addr: u8,
    /// Register address to write to
    pub register: u8,
    /// Data to write
    pub data: [u8; MAX_I2C_DATA_LEN],
    /// Actual length of data
    pub data_len: u8,
}

/// Response confirming write operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct I2cWriteResponse {
    /// Number of bytes written
    pub bytes_written: u8,
}

/// Request to read data from an I2C device
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct I2cRead {
    /// I2C device address (7-bit address)
    pub addr: u8,
    /// Register address to read from
    pub register: u8,
    /// Number of bytes to read
    pub length: u8,
}

/// Response containing read data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct I2cReadResponse {
    /// Data read from the device
    pub data: [u8; MAX_I2C_DATA_LEN],
    /// Actual length of data
    pub data_len: u8,
}

/// Error types that can occur during I2C/UART operations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WireError {
    /// I2C bus error
    I2cBusError,
    /// I2C device did not acknowledge
    I2cNack,
    /// I2C timeout
    I2cTimeout,
    /// UART framing error
    UartFrameError,
    /// UART overrun error
    UartOverrunError,
    /// UART parity error
    UartParityError,
    /// UART timeout (no data received within expected time)
    UartTimeout,
    /// Invalid parameters (e.g., data too long)
    InvalidParams,
    /// Failed to deserialize request
    DeserializationError,
    /// Failed to serialize response
    SerializationError,
    /// Buffer overflow
    BufferOverflow,
    /// Unknown error
    Unknown,
}

/// Request to scan a range of I2C addresses
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct I2cScan {
    /// Start address (inclusive), 7-bit I2C address
    pub start_addr: u8,
    /// End address (inclusive), 7-bit I2C address
    pub end_addr: u8,
}

/// Response containing detected I2C device addresses
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct I2cScanResponse {
    /// Detected device addresses (7-bit)
    pub devices: [u8; MAX_I2C_SCAN_RESULTS],
    /// Actual number of devices reported
    pub count: u8,
}

/// Request to write data to UART
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UartWrite {
    /// Data to write
    pub data: [u8; MAX_UART_DATA_LEN],
    /// Actual length of data
    pub data_len: u8,
}

/// Response confirming UART write operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UartWriteResponse {
    /// Number of bytes written
    pub bytes_written: u8,
}

/// Request to read data from UART
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UartRead {
    /// Maximum number of bytes to read
    pub max_length: u8,
    /// Timeout in milliseconds (0 = non-blocking, just return available data)
    pub timeout_ms: u16,
}

/// Response containing UART read data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UartReadResponse {
    /// Data read from UART
    pub data: [u8; MAX_UART_DATA_LEN],
    /// Actual length of data read
    pub data_len: u8,
}

/// Handshake request (empty — just a ping to identify the device)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandshakeRequest;

/// Handshake response containing device identity
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandshakeResponse {
    /// Manufacturer name (UTF-8, zero-padded)
    pub manufacturer: [u8; MAX_HANDSHAKE_STR_LEN],
    pub manufacturer_len: u8,
    /// Product name (UTF-8, zero-padded)
    pub product: [u8; MAX_HANDSHAKE_STR_LEN],
    pub product_len: u8,
}
