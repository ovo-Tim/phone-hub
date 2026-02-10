# Phone Hub I2C Bridge

This project implements a postcard-rpc inspired I2C bridge that exposes I2C operations from an STM32L053R8 microcontroller to a host PC over USB CDC-ACM.

## Project Structure

```
.
├── protocol/       # Shared message definitions (no_std)
├── firmware/       # STM32 embedded firmware (no_std)
└── README.md
```

## Protocol

The system uses postcard serialization with COBS framing over USB serial. Each message consists of:
- **Key** (u64): Identifies the message type
- **Sequence number** (u32): For matching requests/responses
- **Body**: Postcard-serialized request or response

### Supported Operations

- **I2C Write**: Write data to an I2C device at a specific register
- **I2C Read**: Read data from an I2C device starting at a specific register

## Building

### Firmware

```bash
cd firmware
cargo build --release --bin main
```


## Flashing Firmware

```bash
cd firmware
cargo run --release --bin main
```

Or use probe-rs directly:

```bash
probe-rs run --chip STM32L053R8 target/thumbv6m-none-eabi/release/main
```


## Hardware Setup

### I2C Connections

The firmware uses I2C2 on the STM32L053R8:
- **SCL**: PB10
- **SDA**: PB11

**Important**: I2C requires pull-up resistors (typically 4.7kΩ) on both SDA and SCL lines.

### USB Connection

- **USB D+**: PA12
- **USB D-**: PA11

### Example: Connecting MPU6050

```
STM32L053R8          MPU6050
-----------          -------
PB10 (SCL) ------+-- SCL
PB11 (SDA) ------+-- SDA
3V3          ------- VCC
GND          ------- GND
                |
               4.7kΩ pull-ups to 3V3
```

## Troubleshooting

### Firmware not responding

1. Check that the device appears as `/dev/ttyACM0` (or similar)
2. Verify USB connection
3. Check probe-rs/defmt logs for errors

### I2C errors

1. **NACK errors**: Device not responding
   - Verify I2C address is correct
   - Check physical connections
   - Ensure pull-up resistors are present

2. **Timeout errors**:
   - Check I2C clock speed (default 100kHz)
   - Verify SDA/SCL connections

3. **Bus errors**:
   - Check for shorts on I2C lines
   - Verify pull-up resistors

### Permission denied on /dev/ttyACM0

On Linux, add your user to the `dialout` group:

```bash
sudo usermod -a -G dialout $USER
```

Then log out and back in.

## Protocol Details

### Message Format

Each message is encoded as a tuple `(key: u64, seq_no: u32, body: &[u8])` using postcard serialization, then framed with COBS encoding. The COBS frame is terminated with a zero byte.

### Keys

- **I2C_WRITE_KEY**: `0x8f3a7c2b1e5d4a90`
- **I2C_READ_KEY**: `0x7e2c9b4f3a1d6c80`

### I2C Write Request

```rust
struct I2cWrite {
    addr: u8,          // I2C device address (7-bit)
    register: u8,      // Register address
    data: [u8; 32],    // Data to write
    data_len: u8,      // Actual length of data
}
```

### I2C Write Response

```rust
struct I2cWriteResponse {
    bytes_written: u8,  // Number of bytes written
}
```

### I2C Read Request

```rust
struct I2cRead {
    addr: u8,       // I2C device address (7-bit)
    register: u8,   // Register address to read from
    length: u8,     // Number of bytes to read
}
```

### I2C Read Response

```rust
struct I2cReadResponse {
    data: [u8; 32],    // Data read
    data_len: u8,      // Actual length of data
}
```

### Error Response

```rust
enum WireError {
    I2cBusError,
    I2cNack,
    I2cTimeout,
    InvalidParams,
    DeserializationError,
    SerializationError,
    BufferOverflow,
    Unknown,
}
```

## License

Apache-2.0
