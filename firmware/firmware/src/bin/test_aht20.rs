#![no_std]
#![no_main]

use defmt::*;
use embassy_executor::Spawner;
use embassy_stm32::i2c;
use embassy_stm32::time::Hertz;
use embassy_stm32::usb;
use embassy_stm32::{bind_interrupts, mode::Blocking, peripherals};
use embassy_time::Timer;
use embedded_hal::blocking::i2c::{Read, Write, WriteRead};
use {defmt_rtt as _, panic_probe as _};

bind_interrupts!(struct Irqs {
    USB => usb::InterruptHandler<peripherals::USB>;
});

// AHT20 I2C address
const AHT20_ADDR: u8 = 0x38;

// AHT20 commands
const CMD_STATUS: u8 = 0x71;
const CMD_INIT: [u8; 3] = [0xBE, 0x08, 0x00];
const CMD_TRIGGER_MEASUREMENT: [u8; 3] = [0xAC, 0x33, 0x00];
const CMD_SOFT_RESET: u8 = 0xBA;

// Status byte bit masks
const STATUS_BUSY: u8 = 0x80;
const STATUS_CALIBRATED: u8 = 0x08;

// Initialize AHT20: send init command if not calibrated
fn init_aht20(i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>) -> Result<(), i2c::Error> {
    // Read status byte (send 0x71 command first per datasheet)
    let mut status = [0u8];
    i2c.write_read(AHT20_ADDR, &[CMD_STATUS], &mut status)?;

    // Check if calibration bit is set
    if (status[0] & STATUS_CALIBRATED) == 0 {
        info!("AHT20 not calibrated, sending init command...");
        i2c.write(AHT20_ADDR, &CMD_INIT)?;
    } else {
        info!("AHT20 already calibrated");
    }

    Ok(())
}

// Soft reset AHT20
fn soft_reset_aht20(i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>) -> Result<(), i2c::Error> {
    i2c.write(AHT20_ADDR, &[CMD_SOFT_RESET])?;
    Ok(())
}

// Trigger measurement on AHT20
fn trigger_measurement(i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>) -> Result<(), i2c::Error> {
    i2c.write(AHT20_ADDR, &CMD_TRIGGER_MEASUREMENT)?;
    Ok(())
}

// Read status byte (must send 0x71 command first per datasheet)
fn read_status(i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>) -> Result<u8, i2c::Error> {
    let mut buf = [0u8];
    i2c.write_read(AHT20_ADDR, &[CMD_STATUS], &mut buf)?;
    Ok(buf[0])
}

// Check if sensor is busy
fn is_busy(i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>) -> Result<bool, i2c::Error> {
    let status = read_status(i2c)?;
    Ok((status & STATUS_BUSY) != 0)
}

// Read measurement data (6 bytes: status + 20-bit humidity + 20-bit temperature)
fn read_measurement(
    i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>,
) -> Result<(f32, f32), i2c::Error> {
    let mut buf = [0u8; 7];
    i2c.read(AHT20_ADDR, &mut buf)?;

    // Check status byte
    let status = buf[0];
    if (status & STATUS_BUSY) != 0 {
        warn!("AHT20 still busy during read");
    }

    // Extract humidity (20 bits): buf[1], buf[2], buf[3] upper 4 bits
    let humidity_raw =
        ((buf[1] as u32) << 12) | ((buf[2] as u32) << 4) | ((buf[3] as u32) >> 4);

    // Extract temperature (20 bits): buf[3] lower 4 bits, buf[4], buf[5]
    let temperature_raw =
        (((buf[3] & 0x0F) as u32) << 16) | ((buf[4] as u32) << 8) | (buf[5] as u32);

    // Convert to physical units
    // Humidity = (raw / 2^20) * 100 %RH
    let humidity = (humidity_raw as f32 / 1048576.0) * 100.0;

    // Temperature = (raw / 2^20) * 200 - 50 °C
    let temperature = (temperature_raw as f32 / 1048576.0) * 200.0 - 50.0;

    Ok((humidity, temperature))
}

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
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

    info!("AHT20 Temperature/Humidity Sensor Test");

    let mut conf = embassy_stm32::i2c::Config::default();
    conf.frequency = Hertz(100_000); // 100kHz standard mode
    info!("I2C frequency: {:?}", &conf.frequency);

    let mut i2c = i2c::I2c::new_blocking(p.I2C2, p.PB10, p.PB11, conf);

    // Wait for I2C bus to stabilize
    Timer::after_millis(100).await;

    info!("I2C SCL=PB10, SDA=PB11");

    // Keep trying to connect and read from AHT20
    let mut initialized = false;

    loop {
        // Try to initialize if not yet done
        if !initialized {
            info!("Attempting to communicate with AHT20 at address 0x{:02x}...", AHT20_ADDR);

            match read_status(&mut i2c) {
                Ok(status) => {
                    info!("AHT20 responded, status: 0x{:02x}", status);
                    info!("  Busy: {}", (status & STATUS_BUSY) != 0);
                    info!("  Calibrated: {}", (status & STATUS_CALIBRATED) != 0);

                    // Initialize AHT20
                    info!("Initializing AHT20...");
                    match init_aht20(&mut i2c) {
                        Ok(_) => {
                            info!("AHT20 initialized successfully");
                            Timer::after_millis(40).await;
                            initialized = true;
                        }
                        Err(e) => {
                            warn!("Failed to initialize AHT20: {:?}", e);
                            Timer::after_millis(1000).await;
                            continue;
                        }
                    }
                }
                Err(e) => {
                    warn!("Failed to communicate with AHT20: {:?}", e);
                    warn!("Check wiring: SDA=PB11, SCL=PB10, VDD=3.3V, GND");
                    warn!("Retrying in 2 seconds...");
                    Timer::after_millis(2000).await;
                    continue;
                }
            }
        }

        // Trigger measurement
        match trigger_measurement(&mut i2c) {
            Ok(_) => {}
            Err(e) => {
                warn!("Failed to trigger measurement: {:?}", e);
                initialized = false; // Reset to retry init
                Timer::after_millis(1000).await;
                continue;
            }
        }

        // Wait for measurement to complete (AHT20 needs ~80ms)
        Timer::after_millis(80).await;

        // Poll until not busy (with timeout)
        let mut timeout = 10;
        while timeout > 0 {
            match is_busy(&mut i2c) {
                Ok(busy) => {
                    if !busy {
                        break;
                    }
                }
                Err(e) => {
                    warn!("Failed to read status: {:?}", e);
                    break;
                }
            }
            Timer::after_millis(10).await;
            timeout -= 1;
        }

        if timeout == 0 {
            warn!("Timeout waiting for AHT20 measurement");
            continue;
        }

        // Read measurement
        match read_measurement(&mut i2c) {
            Ok((humidity, temperature)) => {
                info!(
                    "Temperature: {} °C, Humidity: {} %RH",
                    temperature, humidity
                );
            }
            Err(e) => {
                warn!("Failed to read measurement: {:?}", e);
                initialized = false; // Reset to retry init
            }
        }

        // Wait before next reading
        Timer::after_millis(2000).await;
    }
}
