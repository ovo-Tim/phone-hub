#![no_std]
#![no_main]

use defmt::{panic, *};
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_futures::select::{select, Either};
use embassy_stm32::i2c::{self, I2c};
use embassy_stm32::mode::Blocking;
use embassy_stm32::time::Hertz;
use embassy_stm32::usart;
use embassy_stm32::usb::{self, Driver, Instance};
use embassy_stm32::{bind_interrupts, peripherals};
use embassy_sync::blocking_mutex::raw::ThreadModeRawMutex;
use embassy_sync::channel::{Channel, Sender};
use embassy_usb::Builder;
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embassy_usb::driver::EndpointError;
use phone_hub_protocol::*;
use postcard::{from_bytes, to_slice_cobs};
use static_cell::StaticCell;
use {defmt_rtt as _, panic_probe as _};

bind_interrupts!(struct Irqs {
    USB => usb::InterruptHandler<peripherals::USB>;
});

// Memory configuration constants (tuned for STM32L053R8's 8KB RAM).
// In general: larger values = more buffering/throughput but higher RAM usage,
// smaller values = less RAM but more risk of overflows or back‑pressure stalls.

// Max number of response packets that can be queued when USB is slower than I2C.
// Increasing this smooths bursty I2C traffic (fewer send() .await points blocking),
// but each extra slot costs a whole ResponsePacket worth of RAM.
const RESPONSE_CHANNEL_CAPACITY: usize = 1;

// Number of concurrent I2C handler tasks in the Embassy executor.
// Higher values allow more I2C requests in flight at once (better latency under load),
// but each task instance has its own stack, so this directly increases RAM usage.
const I2C_TASK_POOL_SIZE: usize = 1;

// USB descriptor buffer sizes (config + BOS + control endpoint).
// Making these too small will panic or truncate when building USB descriptors,
// but oversizing them reserves static RAM that is never used at runtime.
const USB_CONFIG_DESC_SIZE: usize = 96;
const USB_BOS_DESC_SIZE: usize = 64;
const USB_CONTROL_BUF_SIZE: usize = 64; // EP0 max packet size at full‑speed USB.

// RPC / COBS working buffers used for CDC‑ACM transfers.
// Larger buffers allow bigger encoded messages per frame (fewer USB packets),
// but cost RAM and slightly increase worst‑case copy/parse time per message.
const RPC_READ_BUF_SIZE: usize = 64; // Single USB bulk packet from host.
const RPC_WRITE_BUF_SIZE: usize = 96; // Max serialized response frame size.
const RPC_COBS_BUF_SIZE: usize = 96; // Max COBS‑encoded frame size we accept.

// Static I2C peripheral
static I2C_BUS: StaticCell<
    embassy_sync::mutex::Mutex<ThreadModeRawMutex, Option<I2c<'static, Blocking, i2c::Master>>>,
> = StaticCell::new();

// Static UART peripheral (combined TX/RX to save memory)
static UART: StaticCell<
    embassy_sync::mutex::Mutex<ThreadModeRawMutex, Option<usart::Uart<'static, Blocking>>>,
> = StaticCell::new();

// Channel for sending responses back to USB
static RESPONSE_CHANNEL: StaticCell<
    Channel<ThreadModeRawMutex, ResponsePacket, RESPONSE_CHANNEL_CAPACITY>,
> = StaticCell::new();

// Message packet with key and sequence number
#[derive(Debug)]
struct MessagePacket {
    key: u64,
    seq_no: u32,
    data: [u8; 64],
    data_len: usize,
}

#[derive(Debug)]
struct ResponsePacket {
    key: u64,
    seq_no: u32,
    data: [u8; 64],
    data_len: usize,
}

// Handler for I2C write requests
async fn handle_i2c_write(
    seq_no: u32,
    request: I2cWrite,
    i2c_bus: &embassy_sync::mutex::Mutex<
        ThreadModeRawMutex,
        Option<I2c<'static, Blocking, i2c::Master>>,
    >,
    response_sender: &Sender<
        'static,
        ThreadModeRawMutex,
        ResponsePacket,
        RESPONSE_CHANNEL_CAPACITY,
    >,
) {
    info!(
        "I2C write: addr=0x{:02x}, reg=0x{:02x}, len={}",
        request.addr, request.register, request.data_len
    );

    // Check length
    if request.data_len as usize > MAX_I2C_DATA_LEN {
        let error = WireError::InvalidParams;
        let mut buf = [0u8; 64];
        if let Ok(serialized) = postcard::to_slice(&error, &mut buf) {
            let data_len = serialized.len();
            let mut data = [0u8; 64];
            data[..data_len].copy_from_slice(serialized);
            let _ = response_sender
                .send(ResponsePacket {
                    key: I2C_WRITE_KEY,
                    seq_no,
                    data,
                    data_len,
                })
                .await;
        }
        return;
    }

    // Prepare write buffer: [register, data...]
    let mut write_buf = [0u8; MAX_I2C_DATA_LEN + 1];
    let data_len = request.data_len as usize;
    write_buf[0] = request.register;
    write_buf[1..=data_len].copy_from_slice(&request.data[..data_len]);

    // Perform I2C write
    let mut i2c_lock = i2c_bus.lock().await;
    if let Some(ref mut i2c) = *i2c_lock {
        match i2c.blocking_write(request.addr, &write_buf[..=data_len]) {
            Ok(_) => {
                info!("I2C write successful");
                let response = I2cWriteResponse {
                    bytes_written: request.data_len,
                };
                let mut buf = [0u8; 64];
                if let Ok(serialized) = postcard::to_slice(&response, &mut buf) {
                    let data_len = serialized.len();
                    let mut data = [0u8; 64];
                    data[..data_len].copy_from_slice(serialized);
                    let _ = response_sender
                        .send(ResponsePacket {
                            key: I2C_WRITE_KEY,
                            seq_no,
                            data,
                            data_len,
                        })
                        .await;
                }
            }
            Err(e) => {
                warn!("I2C write failed: {:?}", e);
                let error = match e {
                    i2c::Error::Bus => WireError::I2cBusError,
                    i2c::Error::Nack => WireError::I2cNack,
                    i2c::Error::Timeout => WireError::I2cTimeout,
                    _ => WireError::Unknown,
                };
                let mut buf = [0u8; 64];
                if let Ok(serialized) = postcard::to_slice(&error, &mut buf) {
                    let data_len = serialized.len();
                    let mut data = [0u8; 64];
                    data[..data_len].copy_from_slice(serialized);
                    let _ = response_sender
                        .send(ResponsePacket {
                            key: I2C_WRITE_KEY,
                            seq_no,
                            data,
                            data_len,
                        })
                        .await;
                }
            }
        }
    }
}

// Handler for I2C read requests
async fn handle_i2c_read(
    seq_no: u32,
    request: I2cRead,
    i2c_bus: &embassy_sync::mutex::Mutex<
        ThreadModeRawMutex,
        Option<I2c<'static, Blocking, i2c::Master>>,
    >,
    response_sender: &Sender<
        'static,
        ThreadModeRawMutex,
        ResponsePacket,
        RESPONSE_CHANNEL_CAPACITY,
    >,
) {
    info!(
        "I2C read: addr=0x{:02x}, reg=0x{:02x}, len={}",
        request.addr, request.register, request.length
    );

    // Check length
    if request.length as usize > MAX_I2C_DATA_LEN {
        let error = WireError::InvalidParams;
        let mut buf = [0u8; 64];
        if let Ok(serialized) = postcard::to_slice(&error, &mut buf) {
            let data_len = serialized.len();
            let mut data = [0u8; 64];
            data[..data_len].copy_from_slice(serialized);
            let _ = response_sender
                .send(ResponsePacket {
                    key: I2C_READ_KEY,
                    seq_no,
                    data,
                    data_len,
                })
                .await;
        }
        return;
    }

    // Perform I2C write-read (write register address, then read data)
    let mut read_buf = [0u8; MAX_I2C_DATA_LEN];
    let length = request.length as usize;

    let mut i2c_lock = i2c_bus.lock().await;
    if let Some(ref mut i2c) = *i2c_lock {
        match i2c.blocking_write_read(request.addr, &[request.register], &mut read_buf[..length]) {
            Ok(_) => {
                info!("I2C read successful");
                let mut response = I2cReadResponse {
                    data: [0; MAX_I2C_DATA_LEN],
                    data_len: request.length,
                };
                response.data[..length].copy_from_slice(&read_buf[..length]);

                let mut buf = [0u8; 64];
                if let Ok(serialized) = postcard::to_slice(&response, &mut buf) {
                    let data_len = serialized.len();
                    let mut data = [0u8; 64];
                    data[..data_len].copy_from_slice(serialized);
                    let _ = response_sender
                        .send(ResponsePacket {
                            key: I2C_READ_KEY,
                            seq_no,
                            data,
                            data_len,
                        })
                        .await;
                }
            }
            Err(e) => {
                warn!("I2C read failed: {:?}", e);
                let error = match e {
                    i2c::Error::Bus => WireError::I2cBusError,
                    i2c::Error::Nack => WireError::I2cNack,
                    i2c::Error::Timeout => WireError::I2cTimeout,
                    _ => WireError::Unknown,
                };
                let mut buf = [0u8; 64];
                if let Ok(serialized) = postcard::to_slice(&error, &mut buf) {
                    let data_len = serialized.len();
                    let mut data = [0u8; 64];
                    data[..data_len].copy_from_slice(serialized);
                    let _ = response_sender
                        .send(ResponsePacket {
                            key: I2C_READ_KEY,
                            seq_no,
                            data,
                            data_len,
                        })
                        .await;
                }
            }
        }
    }
}

// Handler for I2C scan requests
async fn handle_i2c_scan(
    seq_no: u32,
    request: I2cScan,
    i2c_bus: &embassy_sync::mutex::Mutex<
        ThreadModeRawMutex,
        Option<I2c<'static, Blocking, i2c::Master>>,
    >,
    response_sender: &Sender<
        'static,
        ThreadModeRawMutex,
        ResponsePacket,
        RESPONSE_CHANNEL_CAPACITY,
    >,
) {
    info!(
        "I2C scan: start=0x{:02x}, end=0x{:02x}",
        request.start_addr, request.end_addr
    );

    // Validate range
    if request.start_addr > request.end_addr {
        let error = WireError::InvalidParams;
        let mut buf = [0u8; 64];
        if let Ok(serialized) = postcard::to_slice(&error, &mut buf) {
            let data_len = serialized.len();
            let mut data = [0u8; 64];
            data[..data_len].copy_from_slice(serialized);
            let _ = response_sender
                .send(ResponsePacket {
                    key: I2C_SCAN_KEY,
                    seq_no,
                    data,
                    data_len,
                })
                .await;
        }
        return;
    }

    // Perform scan by attempting a zero-length write to each address.
    // Devices that acknowledge the address are reported; NACK simply
    // means "no device" and is not treated as an error.
    let mut result = I2cScanResponse {
        devices: [0; MAX_I2C_SCAN_RESULTS],
        count: 0,
    };

    let mut i2c_lock = i2c_bus.lock().await;
    if let Some(ref mut i2c) = *i2c_lock {
        for addr in request.start_addr..=request.end_addr {
            match i2c.blocking_write(addr, &[]) {
                Ok(_) => {
                    info!("I2C scan: device found at 0x{:02x}", addr);
                    if (result.count as usize) < MAX_I2C_SCAN_RESULTS {
                        result.devices[result.count as usize] = addr;
                        result.count += 1;
                    }
                }
                Err(i2c::Error::Nack) => {
                    // No device at this address; ignore.
                }
                Err(e) => {
                    warn!("I2C scan error at 0x{:02x}: {:?}", addr, e);
                    let error = match e {
                        i2c::Error::Bus => WireError::I2cBusError,
                        i2c::Error::Timeout => WireError::I2cTimeout,
                        _ => WireError::Unknown,
                    };
                    let mut buf = [0u8; 64];
                    if let Ok(serialized) = postcard::to_slice(&error, &mut buf) {
                        let data_len = serialized.len();
                        let mut data = [0u8; 64];
                        data[..data_len].copy_from_slice(serialized);
                        let _ = response_sender
                            .send(ResponsePacket {
                                key: I2C_SCAN_KEY,
                                seq_no,
                                data,
                                data_len,
                            })
                            .await;
                    }
                    return;
                }
            }
        }
    }

    // Send successful scan response
    let mut buf = [0u8; 64];
    if let Ok(serialized) = postcard::to_slice(&result, &mut buf) {
        let data_len = serialized.len();
        let mut data = [0u8; 64];
        data[..data_len].copy_from_slice(serialized);
        let _ = response_sender
            .send(ResponsePacket {
                key: I2C_SCAN_KEY,
                seq_no,
                data,
                data_len,
            })
            .await;
    }
}

// Disconnected error for USB
struct Disconnected {}

impl From<EndpointError> for Disconnected {
    fn from(val: EndpointError) -> Self {
        match val {
            EndpointError::BufferOverflow => panic!("Buffer overflow"),
            EndpointError::Disabled => Disconnected {},
        }
    }
}

// Simple RPC header
#[derive(Debug)]
struct RpcHeader {
    key: u64,
    seq_no: u32,
}

// RPC processing task
async fn rpc_task<'d, T: Instance + 'd>(
    class: &mut CdcAcmClass<'d, Driver<'d, T>>,
    i2c_bus: &'static embassy_sync::mutex::Mutex<
        ThreadModeRawMutex,
        Option<I2c<'static, Blocking, i2c::Master>>,
    >,
    uart: &'static embassy_sync::mutex::Mutex<
        ThreadModeRawMutex,
        Option<usart::Uart<'static, Blocking>>,
    >,
    response_channel: &'static Channel<
        ThreadModeRawMutex,
        ResponsePacket,
        RESPONSE_CHANNEL_CAPACITY,
    >,
    spawner: Spawner,
) -> Result<(), Disconnected> {
    let response_sender = response_channel.sender();
    info!("RPC task started");
    info!("I2C write key: 0x{:016x}", I2C_WRITE_KEY);
    info!("I2C read key: 0x{:016x}", I2C_READ_KEY);
    info!("I2C scan key: 0x{:016x}", I2C_SCAN_KEY);
    info!("UART write key: 0x{:016x}", UART_WRITE_KEY);
    info!("UART read key: 0x{:016x}", UART_READ_KEY);
    info!("Handshake key: 0x{:016x}", HANDSHAKE_KEY);

    let mut read_buf = [0u8; RPC_READ_BUF_SIZE];
    let mut write_buf = [0u8; RPC_WRITE_BUF_SIZE];
    let mut cobs_buf = [0u8; RPC_COBS_BUF_SIZE];
    let mut cobs_pos = 0;

    loop {
        // Use select to handle EITHER incoming USB data OR outgoing responses
        // This prevents deadlock where we wait for USB read while client waits for response
        match select(class.read_packet(&mut read_buf), response_channel.receive()).await {
            Either::First(result) => {
                // USB packet received
                let n = result?;
                let data = &read_buf[..n];

                // Feed data into COBS decoder
                for &byte in data.iter() {
                    if byte == 0 {
                        // End of COBS frame
                        if cobs_pos > 0 {
                            // Decode COBS
                            if let Ok(decoded) =
                                postcard::from_bytes_cobs::<(u64, u32, &[u8])>(&mut cobs_buf[..cobs_pos])
                            {
                                let (key, seq_no, body) = decoded;
                                info!("Received message: key=0x{:016x}, seq={}", key, seq_no);

                                // Handle different message types
                                if key == I2C_WRITE_KEY {
                                    if let Ok(request) = from_bytes::<I2cWrite>(body) {
                                        let _ = spawner.spawn(i2c_write_task(
                                            seq_no,
                                            request,
                                            i2c_bus,
                                            response_sender.clone(),
                                        ));
                                    } else {
                                        warn!("Failed to decode I2C write request");
                                    }
                                } else if key == I2C_READ_KEY {
                                    if let Ok(request) = from_bytes::<I2cRead>(body) {
                                        let _ = spawner.spawn(i2c_read_task(
                                            seq_no,
                                            request,
                                            i2c_bus,
                                            response_sender.clone(),
                                        ));
                                    } else {
                                        warn!("Failed to decode I2C read request");
                                    }
                                } else if key == I2C_SCAN_KEY {
                                    if let Ok(request) = from_bytes::<I2cScan>(body) {
                                        let _ = spawner.spawn(i2c_scan_task(
                                            seq_no,
                                            request,
                                            i2c_bus,
                                            response_sender.clone(),
                                        ));
                                    } else {
                                        warn!("Failed to decode I2C scan request");
                                    }
                                } else if key == UART_WRITE_KEY {
                                    // Handle UART write inline to save task stack memory
                                    if let Ok(request) = from_bytes::<UartWrite>(body) {
                                        let write_len = request.data_len as usize;
                                        let mut uart_lock = uart.lock().await;
                                        if let Some(ref mut u) = *uart_lock {
                                            let result = u.blocking_write(&request.data[..write_len]);
                                            drop(uart_lock);
                                            let mut resp_buf = [0u8; 64];
                                            let resp_data = match result {
                                                Ok(_) => {
                                                    let resp = UartWriteResponse { bytes_written: request.data_len };
                                                    postcard::to_slice(&resp, &mut resp_buf)
                                                }
                                                Err(e) => {
                                                    let error = match e {
                                                        usart::Error::Framing => WireError::UartFrameError,
                                                        usart::Error::Overrun => WireError::UartOverrunError,
                                                        usart::Error::Parity => WireError::UartParityError,
                                                        _ => WireError::Unknown,
                                                    };
                                                    postcard::to_slice(&error, &mut resp_buf)
                                                }
                                            };
                                            if let Ok(serialized) = resp_data {
                                                let dl = serialized.len();
                                                let mut d = [0u8; 64];
                                                d[..dl].copy_from_slice(serialized);
                                                let _ = response_sender.send(ResponsePacket {
                                                    key: UART_WRITE_KEY, seq_no, data: d, data_len: dl,
                                                }).await;
                                            }
                                        }
                                    }
                                } else if key == UART_READ_KEY {
                                    // Handle UART read inline to save task stack memory
                                    if let Ok(request) = from_bytes::<UartRead>(body) {
                                        let max_len = (request.max_length as usize).min(MAX_UART_DATA_LEN);
                                        let mut read_buf = [0u8; MAX_UART_DATA_LEN];
                                        let mut uart_lock = uart.lock().await;
                                        if let Some(ref mut u) = *uart_lock {
                                            let result = u.blocking_read(&mut read_buf[..max_len]);
                                            drop(uart_lock);
                                            let mut resp_buf = [0u8; 64];
                                            match result {
                                                Ok(_) => {
                                                    let mut resp = UartReadResponse {
                                                        data: [0; MAX_UART_DATA_LEN],
                                                        data_len: max_len as u8,
                                                    };
                                                    resp.data[..max_len].copy_from_slice(&read_buf[..max_len]);
                                                    if let Ok(serialized) = postcard::to_slice(&resp, &mut resp_buf) {
                                                        let dl = serialized.len();
                                                        let mut d = [0u8; 64];
                                                        d[..dl].copy_from_slice(serialized);
                                                        let _ = response_sender.send(ResponsePacket {
                                                            key: UART_READ_KEY, seq_no, data: d, data_len: dl,
                                                        }).await;
                                                    }
                                                }
                                                Err(e) => {
                                                    let error = match e {
                                                        usart::Error::Framing => WireError::UartFrameError,
                                                        usart::Error::Overrun => WireError::UartOverrunError,
                                                        usart::Error::Parity => WireError::UartParityError,
                                                        _ => WireError::Unknown,
                                                    };
                                                    if let Ok(serialized) = postcard::to_slice(&error, &mut resp_buf) {
                                                        let dl = serialized.len();
                                                        let mut d = [0u8; 64];
                                                        d[..dl].copy_from_slice(serialized);
                                                        let _ = response_sender.send(ResponsePacket {
                                                            key: UART_READ_KEY, seq_no, data: d, data_len: dl,
                                                        }).await;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } else if key == HANDSHAKE_KEY {
                                    // Handle handshake inline (no I2C needed, saves task stack RAM)
                                    info!("Handshake request received");
                                    let manufacturer = b"ovo-tim";
                                    let product = b"Phone Hub v1";
                                    let mut hs_resp = HandshakeResponse {
                                        manufacturer: [0u8; MAX_HANDSHAKE_STR_LEN],
                                        manufacturer_len: manufacturer.len() as u8,
                                        product: [0u8; MAX_HANDSHAKE_STR_LEN],
                                        product_len: product.len() as u8,
                                    };
                                    hs_resp.manufacturer[..manufacturer.len()]
                                        .copy_from_slice(manufacturer);
                                    hs_resp.product[..product.len()].copy_from_slice(product);
                                    let mut hs_buf = [0u8; 64];
                                    if let Ok(serialized) =
                                        postcard::to_slice(&hs_resp, &mut hs_buf)
                                    {
                                        let dl = serialized.len();
                                        let mut d = [0u8; 64];
                                        d[..dl].copy_from_slice(serialized);
                                        let _ = response_sender
                                            .send(ResponsePacket {
                                                key: HANDSHAKE_KEY,
                                                seq_no,
                                                data: d,
                                                data_len: dl,
                                            })
                                            .await;
                                    }
                                    info!("Handshake response queued");
                                } else {
                                    warn!("Unknown message key: 0x{:016x}", key);
                                }
                            } else {
                                warn!("Failed to decode COBS frame");
                            }
                        }
                        cobs_pos = 0;
                    } else if cobs_pos < cobs_buf.len() {
                        cobs_buf[cobs_pos] = byte;
                        cobs_pos += 1;
                    }
                }
            }
            Either::Second(packet) => {
                // Response ready to send
                let response_tuple = (packet.key, packet.seq_no, &packet.data[..packet.data_len]);
                if let Ok(serialized) = to_slice_cobs(&response_tuple, &mut write_buf) {
                    let _ = class.write_packet(serialized).await;
                    info!(
                        "Sent response, key=0x{:016x}, seq={}",
                        packet.key, packet.seq_no
                    );
                } else {
                    warn!("Failed to serialize response");
                }
            }
        }
    }
}

// Task pool for I2C write operations
#[embassy_executor::task(pool_size = I2C_TASK_POOL_SIZE)]
async fn i2c_write_task(
    seq_no: u32,
    request: I2cWrite,
    i2c_bus: &'static embassy_sync::mutex::Mutex<
        ThreadModeRawMutex,
        Option<I2c<'static, Blocking, i2c::Master>>,
    >,
    response_sender: Sender<'static, ThreadModeRawMutex, ResponsePacket, RESPONSE_CHANNEL_CAPACITY>,
) {
    handle_i2c_write(seq_no, request, i2c_bus, &response_sender).await;
}

// Task pool for I2C read operations
#[embassy_executor::task(pool_size = I2C_TASK_POOL_SIZE)]
async fn i2c_read_task(
    seq_no: u32,
    request: I2cRead,
    i2c_bus: &'static embassy_sync::mutex::Mutex<
        ThreadModeRawMutex,
        Option<I2c<'static, Blocking, i2c::Master>>,
    >,
    response_sender: Sender<'static, ThreadModeRawMutex, ResponsePacket, RESPONSE_CHANNEL_CAPACITY>,
) {
    handle_i2c_read(seq_no, request, i2c_bus, &response_sender).await;
}

// Task pool for I2C scan operations
#[embassy_executor::task(pool_size = 1)]
async fn i2c_scan_task(
    seq_no: u32,
    request: I2cScan,
    i2c_bus: &'static embassy_sync::mutex::Mutex<
        ThreadModeRawMutex,
        Option<I2c<'static, Blocking, i2c::Master>>,
    >,
    response_sender: Sender<'static, ThreadModeRawMutex, ResponsePacket, RESPONSE_CHANNEL_CAPACITY>,
) {
    handle_i2c_scan(seq_no, request, i2c_bus, &response_sender).await;
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    // Configure clocks
    let mut config = embassy_stm32::Config::default();
    {
        use embassy_stm32::rcc::*;
        config.rcc.hsi = true;
        config.rcc.hsi48 = Some(Hsi48Config {
            sync_from_usb: true,
        });
        config.rcc.pll = Some(Pll {
            source: PllSource::HSI,
            mul: PllMul::MUL6, // PLLVCO = 16*6 = 96MHz
            div: PllDiv::DIV3, // 32MHz clock (16 * 6 / 3)
        });
        config.rcc.sys = Sysclk::PLL1_R;
    }

    let p = embassy_stm32::init(config);

    info!("Phone Hub Firmware Started!");

    // Initialize I2C
    let mut i2c_config = embassy_stm32::i2c::Config::default();
    i2c_config.frequency = Hertz(100_000); // 100kHz standard mode
    let i2c = I2c::new_blocking(p.I2C2, p.PB10, p.PB11, i2c_config);

    info!("I2C initialized on PB10 (SCL) and PB11 (SDA)");

    // Store I2C in static
    let i2c_bus = I2C_BUS.init(embassy_sync::mutex::Mutex::new(Some(i2c)));

    // Initialize UART on PA2 (TX) and PA3 (RX)
    let mut uart_config = usart::Config::default();
    uart_config.baudrate = 115200;
    let uart_periph = match usart::Uart::new_blocking(p.USART2, p.PA3, p.PA2, uart_config) {
        Ok(uart) => {
            info!("UART initialized on PA2 (TX) and PA3 (RX) at 115200 baud");
            Some(uart)
        }
        Err(e) => {
            warn!("Failed to initialize UART: {:?}", e);
            None
        }
    };

    // Store UART in static
    let uart = UART.init(embassy_sync::mutex::Mutex::new(uart_periph));

    // Initialize USB
    let driver = Driver::new(p.USB, Irqs, p.PA12, p.PA11);

    let mut usb_config = embassy_usb::Config::new(0x16c0, 0x27dd);
    usb_config.manufacturer = Some("ovo-tim");
    usb_config.product = Some("Phone Hub v1");
    usb_config.serial_number = Some("12345678");

    // USB descriptor buffers
    static CONFIG_DESC: StaticCell<[u8; USB_CONFIG_DESC_SIZE]> = StaticCell::new();
    static BOS_DESC: StaticCell<[u8; USB_BOS_DESC_SIZE]> = StaticCell::new();
    static CONTROL: StaticCell<[u8; USB_CONTROL_BUF_SIZE]> = StaticCell::new();

    let config_desc = CONFIG_DESC.init([0; USB_CONFIG_DESC_SIZE]);
    let bos_desc = BOS_DESC.init([0; USB_BOS_DESC_SIZE]);
    let control = CONTROL.init([0; USB_CONTROL_BUF_SIZE]);

    static STATE: StaticCell<State> = StaticCell::new();
    let state = STATE.init(State::new());

    let mut builder = Builder::new(driver, usb_config, config_desc, bos_desc, &mut [], control);

    let mut class = CdcAcmClass::new(&mut builder, state, 64);

    let mut usb = builder.build();

    info!("USB initialized");

    // Create response channel
    let response_channel = RESPONSE_CHANNEL.init(Channel::new());

    // Run USB and RPC tasks
    let usb_fut = usb.run();
    let rpc_fut = async {
        loop {
            class.wait_connection().await;
            info!("USB Connected");
            let _ = rpc_task(&mut class, i2c_bus, uart, response_channel, spawner).await;
            info!("USB Disconnected");
        }
    };

    join(usb_fut, rpc_fut).await;
}
