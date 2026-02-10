use anyhow::{Context, Result};
use postcard::{from_bytes, to_slice_cobs};
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};

// Re-export protocol types
pub use phone_hub_protocol::*;

// Sequence number generator
static SEQ_NO: AtomicU32 = AtomicU32::new(0);

/// Get the next sequence number
pub fn next_seq() -> u32 {
    SEQ_NO.fetch_add(1, Ordering::Relaxed)
}

/// Encode a message with COBS framing
/// Returns the encoded message including the trailing zero byte
pub fn encode_message<T: Serialize>(key: u64, seq_no: u32, body: &T) -> Result<Vec<u8>> {
    // Serialize the body first
    let mut body_buf = vec![0u8; 256];
    let body_serialized =
        postcard::to_slice(body, &mut body_buf).context("Failed to serialize message body")?;
    let body_vec = body_serialized.to_vec();

    // Create the message tuple: (key, seq_no, body)
    let message = (key, seq_no, body_vec.as_slice());

    // Encode with COBS (includes trailing zero)
    let mut cobs_buf = vec![0u8; 512];
    let encoded =
        to_slice_cobs(&message, &mut cobs_buf).context("Failed to encode message with COBS")?;

    Ok(encoded.to_vec())
}

/// Decode a COBS-framed response
/// Input should be the raw bytes without the trailing zero
pub fn decode_response(data: &mut [u8]) -> Result<(u64, u32, Vec<u8>)> {
    let decoded: (u64, u32, Vec<u8>) =
        postcard::from_bytes_cobs(data).context("Failed to decode COBS response")?;
    Ok(decoded)
}

/// Create an I2C write request message
pub fn create_i2c_write_message(addr: u8, register: u8, data: &[u8]) -> Result<Vec<u8>> {
    if data.len() > MAX_I2C_DATA_LEN {
        anyhow::bail!(
            "Data too long: {} bytes (max {})",
            data.len(),
            MAX_I2C_DATA_LEN
        );
    }

    let seq = next_seq();
    let mut request = I2cWrite {
        addr,
        register,
        data: [0; MAX_I2C_DATA_LEN],
        data_len: data.len() as u8,
    };
    request.data[..data.len()].copy_from_slice(data);

    encode_message(I2C_WRITE_KEY, seq, &request)
}

/// Create an I2C read request message
pub fn create_i2c_read_message(addr: u8, register: u8, length: u8) -> Result<Vec<u8>> {
    if length as usize > MAX_I2C_DATA_LEN {
        anyhow::bail!(
            "Length too long: {} bytes (max {})",
            length,
            MAX_I2C_DATA_LEN
        );
    }

    let seq = next_seq();
    let request = I2cRead {
        addr,
        register,
        length,
    };

    encode_message(I2C_READ_KEY, seq, &request)
}

/// Decode an I2C write response
pub fn decode_i2c_write_response(body: &[u8]) -> Result<I2cWriteResponse> {
    // Try to decode as a successful response first
    if let Ok(response) = from_bytes::<I2cWriteResponse>(body) {
        return Ok(response);
    }

    // If that fails, try to decode as an error
    if let Ok(error) = from_bytes::<WireError>(body) {
        anyhow::bail!("I2C write error: {:?}", error);
    }

    anyhow::bail!("Failed to decode I2C write response")
}

/// Decode an I2C read response
pub fn decode_i2c_read_response(body: &[u8]) -> Result<Vec<u8>> {
    // Try to decode as a successful response first
    if let Ok(response) = from_bytes::<I2cReadResponse>(body) {
        let data_len = response.data_len as usize;
        return Ok(response.data[..data_len].to_vec());
    }

    // If that fails, try to decode as an error
    if let Ok(error) = from_bytes::<WireError>(body) {
        anyhow::bail!("I2C read error: {:?}", error);
    }

    anyhow::bail!("Failed to decode I2C read response")
}

/// Create an I2C scan request message
pub fn create_i2c_scan_message(start_addr: u8, end_addr: u8) -> Result<Vec<u8>> {
    if start_addr > end_addr {
        anyhow::bail!(
            "Invalid scan range: start 0x{:02x} greater than end 0x{:02x}",
            start_addr,
            end_addr
        );
    }

    let seq = next_seq();
    let request = I2cScan {
        start_addr,
        end_addr,
    };

    encode_message(I2C_SCAN_KEY, seq, &request)
}

/// Decode an I2C scan response
pub fn decode_i2c_scan_response(body: &[u8]) -> Result<Vec<u8>> {
    // Try to decode as a successful response first
    if let Ok(response) = from_bytes::<I2cScanResponse>(body) {
        let count = response.count as usize;
        if count > MAX_I2C_SCAN_RESULTS {
            anyhow::bail!(
                "Scan response count {} exceeds MAX_I2C_SCAN_RESULTS {}",
                count,
                MAX_I2C_SCAN_RESULTS
            );
        }
        return Ok(response.devices[..count].to_vec());
    }

    // If that fails, try to decode as an error
    if let Ok(error) = from_bytes::<WireError>(body) {
        anyhow::bail!("I2C scan error: {:?}", error);
    }

    anyhow::bail!("Failed to decode I2C scan response")
}

/// Create a handshake request message
pub fn create_handshake_message() -> Result<Vec<u8>> {
    let seq = next_seq();
    let request = HandshakeRequest;
    encode_message(HANDSHAKE_KEY, seq, &request)
}

/// Create a UART write request message
pub fn create_uart_write_message(data: &[u8]) -> Result<Vec<u8>> {
    if data.len() > MAX_UART_DATA_LEN {
        anyhow::bail!(
            "Data too long: {} bytes (max {})",
            data.len(),
            MAX_UART_DATA_LEN
        );
    }

    let seq = next_seq();
    let mut request = UartWrite {
        data: [0; MAX_UART_DATA_LEN],
        data_len: data.len() as u8,
    };
    request.data[..data.len()].copy_from_slice(data);

    encode_message(UART_WRITE_KEY, seq, &request)
}

/// Create a UART read request message
pub fn create_uart_read_message(max_length: u8, timeout_ms: u16) -> Result<Vec<u8>> {
    if max_length as usize > MAX_UART_DATA_LEN {
        anyhow::bail!(
            "Length too long: {} bytes (max {})",
            max_length,
            MAX_UART_DATA_LEN
        );
    }

    let seq = next_seq();
    let request = UartRead {
        max_length,
        timeout_ms,
    };

    encode_message(UART_READ_KEY, seq, &request)
}

/// Decode a UART write response
pub fn decode_uart_write_response(body: &[u8]) -> Result<UartWriteResponse> {
    // Try to decode as a successful response first
    if let Ok(response) = from_bytes::<UartWriteResponse>(body) {
        return Ok(response);
    }

    // If that fails, try to decode as an error
    if let Ok(error) = from_bytes::<WireError>(body) {
        anyhow::bail!("UART write error: {:?}", error);
    }

    anyhow::bail!("Failed to decode UART write response")
}

/// Decode a UART read response
pub fn decode_uart_read_response(body: &[u8]) -> Result<Vec<u8>> {
    // Try to decode as a successful response first
    if let Ok(response) = from_bytes::<UartReadResponse>(body) {
        let data_len = response.data_len as usize;
        return Ok(response.data[..data_len].to_vec());
    }

    // If that fails, try to decode as an error
    if let Ok(error) = from_bytes::<WireError>(body) {
        anyhow::bail!("UART read error: {:?}", error);
    }

    anyhow::bail!("Failed to decode UART read response")
}

/// Decode a handshake response, returning (manufacturer, product)
pub fn decode_handshake_response(body: &[u8]) -> Result<(String, String)> {
    eprintln!(
        "[handshake decode] body len={}, expected HandshakeResponse size={}",
        body.len(),
        core::mem::size_of::<HandshakeResponse>()
    );

    match from_bytes::<HandshakeResponse>(body) {
        Ok(response) => {
            let manufacturer =
                core::str::from_utf8(&response.manufacturer[..response.manufacturer_len as usize])
                    .context("Invalid UTF-8 in manufacturer")?
                    .to_string();
            let product =
                core::str::from_utf8(&response.product[..response.product_len as usize])
                    .context("Invalid UTF-8 in product")?
                    .to_string();
            return Ok((manufacturer, product));
        }
        Err(e) => {
            eprintln!("[handshake decode] HandshakeResponse deserialize failed: {}", e);
        }
    }

    if let Ok(error) = from_bytes::<WireError>(body) {
        anyhow::bail!("Handshake error: {:?}", error);
    }

    anyhow::bail!("Failed to decode handshake response")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_decode_message() {
        let body = vec![1u8, 2, 3, 4];
        let encoded = encode_message(0x1234567890abcdef, 42, &body).unwrap();

        // The encoded message should end with a zero byte
        assert_eq!(encoded.last(), Some(&0));

        // Decode it (without the trailing zero)
        let mut encoded_without_zero = encoded[..encoded.len() - 1].to_vec();
        let (key, seq_no, decoded_body) = decode_response(&mut encoded_without_zero).unwrap();

        assert_eq!(key, 0x1234567890abcdef);
        assert_eq!(seq_no, 42);
        assert_eq!(decoded_body, body);
    }

    #[test]
    fn test_handshake_roundtrip() {
        // Simulate what the firmware does
        let manufacturer = b"ovo-tim";
        let product = b"Phone Hub v1";

        let mut response = HandshakeResponse {
            manufacturer: [0u8; MAX_HANDSHAKE_STR_LEN],
            manufacturer_len: manufacturer.len() as u8,
            product: [0u8; MAX_HANDSHAKE_STR_LEN],
            product_len: product.len() as u8,
        };
        response.manufacturer[..manufacturer.len()].copy_from_slice(manufacturer);
        response.product[..product.len()].copy_from_slice(product);

        // Step 1: Serialize HandshakeResponse (like firmware does with postcard::to_slice)
        let body_bytes = postcard::to_stdvec(&response).unwrap();
        eprintln!("body_bytes len={}, bytes={:02x?}", body_bytes.len(), body_bytes);

        // Step 2: Wrap in tuple and COBS-encode (like firmware RPC loop)
        let key: u64 = HANDSHAKE_KEY;
        let seq_no: u32 = 2;
        let tuple = (key, seq_no, body_bytes.as_slice());
        let mut cobs_buf = vec![0u8; 512];
        let encoded = postcard::to_slice_cobs(&tuple, &mut cobs_buf).unwrap();
        eprintln!("COBS encoded len={}", encoded.len());

        // Step 3: Strip trailing zero (like read_until_zero does)
        assert_eq!(encoded.last(), Some(&0));
        let mut without_zero = encoded[..encoded.len() - 1].to_vec();

        // Step 4: Decode (like Tauri client does)
        let (dec_key, dec_seq, dec_body) = decode_response(&mut without_zero).unwrap();
        assert_eq!(dec_key, HANDSHAKE_KEY);
        assert_eq!(dec_seq, 2);
        eprintln!("decoded body len={}, bytes={:02x?}", dec_body.len(), dec_body);

        // Step 5: Decode HandshakeResponse from body
        let (mfr, prod) = decode_handshake_response(&dec_body).unwrap();
        assert_eq!(mfr, "ovo-tim");
        assert_eq!(prod, "Phone Hub v1");
    }

    #[test]
    fn test_create_i2c_write_message() {
        let msg = create_i2c_write_message(0x38, 0x00, &[0xAC, 0x33, 0x00]).unwrap();
        assert!(!msg.is_empty());
        assert_eq!(msg.last(), Some(&0)); // Should end with zero byte
    }

    #[test]
    fn test_create_i2c_read_message() {
        let msg = create_i2c_read_message(0x38, 0x00, 6).unwrap();
        assert!(!msg.is_empty());
        assert_eq!(msg.last(), Some(&0)); // Should end with zero byte
    }
}
