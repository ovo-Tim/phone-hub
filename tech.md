## Technical Overview

This project implements a programmable USB‑C hub that bridges a phone or PC to external I2C (and experimentally SPI) peripherals. The system is split into:

- **MCU firmware** (`firmware/firmware`) running on an STM32L053R8 — provides **general-purpose I2C read/write APIs only**
- **Shared protocol crate** (`firmware/protocol`) describing all on‑wire messages
- **Tauri backend** (`phone-hub-client/src-tauri`) — handles **all sensor-specific logic** (like AHT20 temperature/humidity parsing)
- **Cross‑platform UI** (`phone-hub-client`) with:
  - a **Nerd Mode** manual I2C console
  - a **plugin UI** for pre‑defined devices such as the AHT20 sensor
- **Android glue code** under `phone-hub-client/src-tauri/gen/android` for integrating Tauri and Rust builds into the Gradle pipeline

The core idea: host code sends framed, postcard‑encoded RPC messages over USB CDC‑ACM to the MCU, which performs **generic I2C transactions** and returns raw data or structured errors. The Tauri backend then interprets this raw data according to sensor-specific protocols.

---

## On‑Wire Protocol (`firmware/protocol`)

The protocol is defined in the `phone-hub-protocol` crate as a `no_std` library so it can be shared between firmware, desktop CLI, and Tauri backend.

- **Serialization & framing**
  - Payloads are serialized with **postcard**.
  - Each message is encoded as a tuple `(key: u64, seq_no: u32, body: &[u8])`.
  - The tuple is COBS‑encoded and terminated with a single `0x00` byte on the wire.
- **Keys and paths**
  - `I2C_WRITE_KEY` / path `"i2c/write"`
  - `I2C_READ_KEY` / path `"i2c/read"`
  - `UART_WRITE_KEY` / path `"uart/write"`
  - `UART_READ_KEY` / path `"uart/read"`
  - `MAX_I2C_DATA_LEN = 32` bytes
  - `MAX_UART_DATA_LEN = 32` bytes
- **Core message types**
  - `I2cWrite { addr, register, data: [u8; MAX_I2C_DATA_LEN], data_len }`
  - `I2cWriteResponse { bytes_written }`
  - `I2cRead { addr, register, length }`
  - `I2cReadResponse { data: [u8; MAX_I2C_DATA_LEN], data_len }`
  - `UartWrite { data: [u8; MAX_UART_DATA_LEN], data_len }`
  - `UartWriteResponse { bytes_written }`
  - `UartRead { max_length, timeout_ms }`
  - `UartReadResponse { data: [u8; MAX_UART_DATA_LEN], data_len }`
  - `WireError` enum for standardized error reporting (I2C bus error, NACK, timeout, UART framing/overrun/parity errors, invalid params, (de)serialization issues, buffer overflow, unknown).

Sequence numbers let hosts match responses to requests; they are generated in host‑side helpers and echoed by the firmware.

---

## MCU Firmware (`firmware/firmware`)

### Platform and dependencies

- Target: **STM32L053R8** microcontroller.
- Built on **Embassy**:
  - `embassy-stm32`, `embassy-executor`, `embassy-time`, `embassy-usb`, `embassy-sync`, `embassy-futures`.
- Logging and panic:
  - `defmt` + `defmt-rtt`, `panic-probe`.
- I/O abstractions:
  - `embedded-hal`, `embedded-io(-async)`, `embedded-storage`, `heapless`, `static_cell`, `portable-atomic`.

### Hardware bindings

- **I2C bus**
  - Peripheral: `I2C2`
  - Pins: `PB10` (SCL), `PB11` (SDA)
  - Default speed: 100 kHz.
  - Exposed as a blocking `I2c<'static, Blocking, i2c::Master>` wrapped in an Embassy mutex for safe sharing between tasks.
- **UART**
  - Peripheral: `USART2`
  - Pins: `PA2` (TX), `PA3` (RX)
  - Default baud rate: 115200.
  - Exposed as blocking `UartTx` and `UartRx` wrapped in Embassy mutexes for safe sharing between tasks.
- **USB device**
  - Peripheral: `USB` FS
  - Pins: `PA12` (D+), `PA11` (D−)
  - Exposed as an **CDC‑ACM** class via `embassy-usb`.

### Main firmware binary (`src/bin/main.rs`)

The main binary `phone-hub-firmware` is a `#![no_std]`, `#![no_main]` Embassy application that:

- Configures STM32 clocks (HSI, HSI48 synced from USB, PLL to 32 MHz system clock).
- Initializes the I2C bus on `PB10/PB11`.
- Builds a USB CDC‑ACM device with:
  - configurable vendor/product IDs,
  - descriptor buffers sized for the STM32L0 RAM budget.
- Creates a `Channel<WireError/response>` to queue responses from I2C handlers back to the USB task.

#### RPC processing loop

The `rpc_task` function is the central message loop:

- Reads USB bulk packets into a small buffer.
- Accumulates bytes into a COBS buffer until `0x00` is seen (end of frame).
- Decodes the frame as `(key, seq_no, &[u8])`.
- Dispatches based on `key`:
  - For `I2C_WRITE_KEY`, postcard‑decodes `I2cWrite` and spawns an `i2c_write_task`.
  - For `I2C_READ_KEY`, postcard‑decodes `I2cRead` and spawns an `i2c_read_task`.
- The I2C tasks:
  - Validate length against `MAX_I2C_DATA_LEN`.
  - For writes: construct `[register, data…]` and call `blocking_write`.
  - For reads: perform `blocking_write_read` (register select + read).
  - Map `embassy_stm32::i2c::Error` variants into `WireError`.
  - Serialize either a success response (`I2cWriteResponse` / `I2cReadResponse`) or `WireError` into a `ResponsePacket`, and `send` it into the channel.
- The RPC loop drains the response channel, COBS‑encodes `(key, seq_no, body)` tuples and writes them back over USB.

The number of concurrent handler tasks and channel capacity are compile‑time tunables to trade RAM vs. throughput.

### Test / demo firmware binaries

Additional `no_std` binaries exist for hardware bring‑up and debugging:

- **`test_i2c.rs`**
  - Directly talks to an **MPU6050** IMU over I2C2.
  - Verifies WHO_AM_I, wakes the device, then repeatedly logs accelerometer, gyroscope, and temperature readings (with physical unit conversion).
  - Useful for probing signal integrity and verifying pull‑ups.
- **`test_spi.rs`**
  - Initializes **SPI2** on `PB13/PB15/PB14` with `PA15` as chip‑select.
  - Continuously transfers a buffer of `0x0A` bytes and logs the transfers.
  - Used to validate SPI wiring and clock configuration.
- **`test_usb.rs`**
  - Minimal USB CDC‑ACM echo server.
  - Reads packets, increments each byte by 1, and writes them back.
  - Useful for verifying USB connectivity and endpoint configuration independent of I2C logic.

---

## Tauri Backend (`phone-hub-client/src-tauri`)

The Tauri backend provides a cross‑platform host implementation with RPC logic similar to the CLI, but exposed as Tauri commands.

- **Entry point (`main.rs`)**
  - Calls `phone_hub_client_lib::run()`.
- **`lib.rs`**
  - Registers plugins:
    - `tauri-plugin-opener` (opening URLs/files).
    - `tauri-plugin-serialplugin` (serial access from the frontend).
  - Creates a shared `SerialManager` and `AppState`.
  - Exposes Tauri commands:
    - `list_ports`, `connect`, `disconnect`, `get_connected_port`
    - `i2c_write`, `i2c_read`, `i2c_scan`
    - `uart_write`, `uart_read`
    - `read_aht20`

### Serial abstraction (`serial.rs`)

`SerialManager` wraps `tauri-plugin-serialplugin`’s `available_ports`, `open`, `close`, `write_binary`, and `read_binary` APIs:

- Tracks the currently opened port in an `Arc<Mutex<Option<String>>>`.
- Provides:
  - `list_ports()` → list of `{ port_name, port_type }`.
  - `connect(port)` / `disconnect()`.
  - `write(&[u8])` for sending framed protocol messages.
  - `read_until_zero(timeout_ms)` which accumulates bytes until a `0x00` delimiter or timeout.

This mirrors the CLI’s serial handling but uses Tauri’s cross‑platform serial plugin instead of `serialport`.

### Protocol helpers (`protocol.rs`)

The `protocol` module is a convenience layer around `phone-hub-protocol` for the Tauri backend:

- Provides a global sequence counter (`next_seq()`).
- `encode_message(key, seq, body)` / `decode_response(&mut [u8])`.
- High‑level helpers:
  - `create_i2c_write_message(addr, register, data)`.
  - `create_i2c_read_message(addr, register, length)`.
  - `decode_i2c_write_response(body)` and `decode_i2c_read_response(body)` which interpret either a success struct or `WireError` and return `Result<…>`.

### RPC client (`rpc_client.rs`)

`RpcClient` is the high‑level interface used by Tauri commands:

- **Generic I2C operations:**
  - `i2c_write(addr, register, data)`:
    - Builds a message via `create_i2c_write_message`.
    - Sends it through `SerialManager::write`.
    - Reads a frame via `read_until_zero`.
    - Decodes and checks `key == I2C_WRITE_KEY`.
    - Returns `I2cWriteResponse` or a detailed error.
  - `i2c_read(addr, register, length)`:
    - Symmetric to `i2c_write`, but expects `I2C_READ_KEY` and returns `Vec<u8>`.

- **Sensor-specific logic (all implemented in the Tauri backend):**
  - `read_aht20()`:
    - **Uses generic I2C APIs** to implement AHT20-specific protocol:
      1. Sends the AHT20 trigger command `[0xAC, 0x33, 0x00]` to address `0x38` via `i2c_write`.
      2. Waits ~80 ms using `tokio::time::sleep`.
      3. Performs a 6‑byte I2C read via `i2c_read`.
      4. **Interprets bits** into `temperature (°C)` and `humidity (%)` according to AHT20 datasheet.
    - Returns a strongly typed `AHT20Data { temperature, humidity }`.
    - **This demonstrates the architecture**: firmware provides generic I2C primitives, while the Tauri backend handles sensor-specific protocols and data parsing.

### Tauri commands (`commands.rs`)

Tauri commands bridge frontend JS → Rust backend:

- `AppState` holds:
  - `serial: Arc<SerialManager>`
  - `rpc: Arc<Mutex<Option<RpcClient>>>`
- `connect(port)`:
  - Opens the serial port.
  - Constructs and stores an `RpcClient`.
- `disconnect()`:
  - Closes the port and clears the client.
- `i2c_write` / `i2c_read` / `read_aht20`:
  - Look up the `RpcClient` from state.
  - Forward arguments to the corresponding methods and map `anyhow::Error` into user‑visible strings.

---

## Frontend UI (`phone-hub-client/src`)

The UI is a Vue 3 + Vuetify SPA built on top of the Tauri backend.

### API layer (`src/api/tauri.ts`)

Typed wrappers around `tauri::invoke`:

- `listPorts`, `connect`, `disconnect`, `getConnectedPort`.
- `i2cWrite`, `i2cRead`, `readAht20`.
- Utility functions for:
  - Hex parsing/formatting (`parseHex`, `toHex`).
  - Presenting byte arrays in hex/ASCII/decimal/binary (`bytesToHex`, `bytesToAscii`, `bytesToDecimal`, `bytesToBinary`).

### Device connection component (`DeviceConnection.vue`)

Provides the **connection management** UI:

- Lists ports using `listPorts()` and allows selection.
- Single **Connect** / **Disconnect** button with loading states.
- Emits `connectionChange` events so parent components can enable/disable functionality.
- Shows success state (connected port) and error messages if listing or connecting fails.

### Nerd Mode (`NerdMode.vue`)

Implements the "Nerd Mode" console for I2C and UART:

- **I2C Bus Scan**:
  - Inputs for start and end address range.
  - Scans the I2C bus and displays detected device addresses.
- **I2C Write**:
  - Inputs for address, register, and comma‑separated hex data.
  - Calls `i2cWrite` and shows the number of bytes written.
  - Logs each operation (with timestamp, parameters, and result/error) into a history list.
- **I2C Read**:
  - Inputs for address, register, and length (1–32 bytes).
  - Calls `i2cRead` and displays the result with multiple decode views:
    - Hex, decimal, binary, ASCII.
  - Supports copying the current decoded view to clipboard.
- **UART Write** (PA2 TX):
  - Supports both hex (comma-separated) and ASCII text input modes.
  - Calls `uartWrite` and shows the number of bytes written.
  - Max 32 bytes per write.
- **UART Read** (PA3 RX):
  - Inputs for max length (1–32 bytes) and timeout (0 for non-blocking).
  - Calls `uartRead` and displays the result with multiple decode views:
    - Hex, decimal, binary, ASCII.
  - Supports copying the current decoded view to clipboard.
- **History**:
  - Shows past I2C reads/writes with quick "replay" support to re‑fill the form based on a previous operation.

This mode is aimed at advanced users who want raw bus access to arbitrary I2C devices and UART communication.

### AHT20 plugin (`components/plugins/AHT20Sensor.vue`)

Provides a **user‑friendly plugin UI** for the AHT20 sensor:

- Large cards showing:
  - Temperature in °C and °F.
  - Relative humidity in percent with a progress bar visualization.
- Single **Read Sensor** button that calls `readAht20()` via the Tauri API.
- Displays the last update time and any errors returned from the backend.

This demonstrates the “pre‑made plugin” concept described in the main README.

---

## Android Integration (`phone-hub-client/src-tauri/gen/android`)

The Android artifacts are generated by Tauri and then extended with custom build logic for Rust:

- **`app/src/main/java/com/tim/phone_hub_client/MainActivity.kt`**
  - Extends `TauriActivity` and enables edge‑to‑edge drawing.
  - Entry point for the Android app; the webview and Rust side are initialized by Tauri.
- **Custom Gradle plugin (`buildSrc`)**
  - `RustPlugin.kt`:
    - Adds an `"abi"` flavor dimension with flavors for:
      - `universal` (all ABIs).
      - Per‑arch flavors (`arm64`, `arm`, `x86`, `x86_64`) tied to specific `abiFilters`.
    - After evaluation, wires **Rust build tasks** into the Android build graph:
      - For each profile (`debug`/`release`) and each target triple, creates tasks like `rustBuildArm64Release`.
      - Ensures `merge<Flavor><Profile>JniLibFolders` depends on the corresponding Rust build task so the native libraries are present when packaging.
  - `BuildTask.kt`:
    - A `DefaultTask` in charge of actually running the Tauri CLI.
    - Invokes `pnpm tauri android android-studio-script` from the configured `rootDirRel`.
    - Passes `--release` and `--target` flags based on task inputs.
    - On Windows, tries several executable suffixes (`.exe`, `.cmd`, `.bat`) to locate `pnpm`.

This setup ensures Rust/Tauri artifacts are built for each ABI flavor and picked up by Gradle as JNI libraries.

---

## Adding New Devices or Sensors

The architecture cleanly separates **generic I2C transport** (firmware) from **sensor-specific logic** (Tauri backend). To add support for a new sensor:

- **1. Define protocol types**
  - Add new request/response structs and, if needed, new keys/paths in `firmware/protocol/src/lib.rs`.
  - Keep them `no_std` and `serde`‑serializable.
- **2. Implement firmware handlers**
  - Extend `rpc_task`’s dispatch logic to recognize new keys.
  - Implement handler functions that interact with hardware (I2C/SPI/GPIO) and publish responses via the `RESPONSE_CHANNEL`.
- **3. Update host libraries**
  - CLI: add new `clap` subcommands and corresponding `I2cClient` helpers if needed.
  - Tauri backend:
    - Add helpers in `protocol.rs` for encoding/decoding new messages.
    - Extend `RpcClient` with new async methods.
    - Expose them as new Tauri commands in `commands.rs`.
- **4. Build UI**
  - For **Nerd Mode**, nothing is required; users can already send arbitrary I2C commands.
  - For **new plugins**, create a Vue component under `components/plugins/` that calls the new Tauri commands and visualizes the data.

By keeping the protocol in a shared crate and mirroring the same message framing on all hosts, the system stays consistent and relatively easy to evolve.

