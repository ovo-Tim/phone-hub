#![no_std]
#![no_main]

use defmt::*;
use embassy_executor::Spawner;
use embassy_stm32::i2c;
use embassy_stm32::time::Hertz;
use embassy_stm32::usb;
use embassy_stm32::{bind_interrupts, mode::Blocking, peripherals};
use embassy_time::Timer;
use embedded_hal::blocking::i2c::{Write, WriteRead};
use {defmt_rtt as _, panic_probe as _};

bind_interrupts!(struct Irqs {
    USB => usb::InterruptHandler<peripherals::USB>;
});

// MPU6050 I2C address (default, AD0 pin low)
const MPU6050_ADDR: u8 = 0x68;

// MPU6050 register addresses
const PWR_MGMT_1: u8 = 0x6B;
const WHO_AM_I: u8 = 0x75;
const ACCEL_XOUT_H: u8 = 0x3B;
const GYRO_XOUT_H: u8 = 0x43;
const TEMP_OUT_H: u8 = 0x41;

// Helper function to write a register to MPU6050
fn write_register(
    i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>,
    reg: u8,
    value: u8,
) -> Result<(), i2c::Error> {
    i2c.write(MPU6050_ADDR, &[reg, value])?;
    Ok(())
}

// Helper function to read a single register
fn read_register(i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>, reg: u8) -> Result<u8, i2c::Error> {
    let mut buf = [0u8];
    i2c.write_read(MPU6050_ADDR, &[reg], &mut buf)?;
    Ok(buf[0])
}

// Helper function to read multiple bytes starting from a register
fn read_bytes(
    i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>,
    reg: u8,
    buf: &mut [u8],
) -> Result<(), i2c::Error> {
    i2c.write_read(MPU6050_ADDR, &[reg], buf)?;
    Ok(())
}

// Initialize MPU6050: wake up the device
fn init_mpu6050(i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>) -> Result<(), i2c::Error> {
    // Power Management Register 1: Wake up device (clear sleep bit)
    // 0x00 = 0000 0000 (no sleep, clock source = internal 8MHz oscillator)
    write_register(i2c, PWR_MGMT_1, 0x00)?;
    Ok(())
}

// Verify MPU6050 by reading WHO_AM_I register (should be 0x68)
fn verify_mpu6050(i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>) -> Result<bool, i2c::Error> {
    let who_am_i = read_register(i2c, WHO_AM_I)?;
    // Should read 0x68
    Ok(who_am_i == 0x68)
}

// Read accelerometer data (returns raw 16-bit values)
// Default range: ±2g, 16384 LSB/g
fn read_accelerometer(
    i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>,
) -> Result<(i16, i16, i16), i2c::Error> {
    let mut buf = [0u8; 6];
    read_bytes(i2c, ACCEL_XOUT_H, &mut buf)?;

    // MPU6050 outputs: X MSB, X LSB, Y MSB, Y LSB, Z MSB, Z LSB
    let x = ((buf[0] as i16) << 8) | buf[1] as i16;
    let y = ((buf[2] as i16) << 8) | buf[3] as i16;
    let z = ((buf[4] as i16) << 8) | buf[5] as i16;

    Ok((x, y, z))
}

// Read gyroscope data (returns raw 16-bit values)
// Default range: ±250°/s, 131 LSB/(°/s)
fn read_gyroscope(
    i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>,
) -> Result<(i16, i16, i16), i2c::Error> {
    let mut buf = [0u8; 6];
    read_bytes(i2c, GYRO_XOUT_H, &mut buf)?;

    // MPU6050 outputs: X MSB, X LSB, Y MSB, Y LSB, Z MSB, Z LSB
    let x = ((buf[0] as i16) << 8) | buf[1] as i16;
    let y = ((buf[2] as i16) << 8) | buf[3] as i16;
    let z = ((buf[4] as i16) << 8) | buf[5] as i16;

    Ok((x, y, z))
}

// Read temperature data (returns raw 16-bit value)
// Temperature = (TEMP_OUT / 340.0) + 35.0
fn read_temperature(i2c: &mut i2c::I2c<'_, Blocking, i2c::Master>) -> Result<i16, i2c::Error> {
    let mut buf = [0u8; 2];
    read_bytes(i2c, TEMP_OUT_H, &mut buf)?;

    let temp = ((buf[0] as i16) << 8) | buf[1] as i16;
    Ok(temp)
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
            mul: PllMul::MUL6, // PLLVCO = 16*6 = 96Mhz
            div: PllDiv::DIV3, // 32Mhz clock (16 * 6 / 3)
        });
        config.rcc.sys = Sysclk::PLL1_R;
    }

    let p = embassy_stm32::init(config);

    info!("Hello World!");

    let mut conf = embassy_stm32::i2c::Config::default();
    // Set I2C frequency to 100kHz (standard mode)
    // For faster communication, you can use 400kHz (fast mode)
    conf.frequency = Hertz(100_000);
    info!("GPIO speed: {:?}", &conf.gpio_speed);
    info!("I2C frequency: {:?}", &conf.frequency);

    let mut i2c = i2c::I2c::new_blocking(p.I2C2, p.PB10, p.PB11, conf);

    // Wait a bit for I2C bus to stabilize
    Timer::after_millis(100).await;

    // Test I2C bus by attempting a simple write (this will generate traffic on oscilloscope)
    info!("Testing I2C bus...");
    let test_result = i2c.write(MPU6050_ADDR, &[WHO_AM_I]);
    match test_result {
        Ok(_) => info!("I2C write succeeded (device may be present)"),
        Err(e) => {
            warn!(
                "I2C write failed: {:?} (this is normal if device not connected)",
                e
            );
            loop {
                let res = i2c.write(MPU6050_ADDR, &[WHO_AM_I]);
                info!("I2C write result: {:?}", res);
            }
        }
    }

    // Verify MPU6050 is present
    info!("Verifying MPU6050...");
    match verify_mpu6050(&mut i2c) {
        Ok(true) => info!("MPU6050 verified (WHO_AM_I register correct)"),
        Ok(false) => {
            warn!("MPU6050 WHO_AM_I register incorrect, but continuing...");
        }
        Err(e) => {
            warn!("Failed to read MPU6050 WHO_AM_I: {:?}", e);
            info!(
                "Note: I2C traffic should still be visible on oscilloscope even if device doesn't respond"
            );
        }
    }

    // Initialize MPU6050 sensor
    match init_mpu6050(&mut i2c) {
        Ok(_) => info!("MPU6050 initialized successfully"),
        Err(e) => loop {
            warn!("Failed to initialize MPU6050: {:?}", e);
            init_mpu6050(&mut i2c);
        },
    }

    // Small delay after initialization
    Timer::after_millis(10).await;

    info!("Reading MPU6050 sensor data...");
    info!("I2C SCL should be on PB10, SDA should be on PB11");
    info!("Connect oscilloscope to these pins to see I2C traffic");
    info!("IMPORTANT: I2C requires pull-up resistors (typically 4.7kΩ) on SDA and SCL!");
    info!("Without pull-ups, you won't see proper I2C signals on the oscilloscope");

    loop {
        // Read accelerometer data
        match read_accelerometer(&mut i2c) {
            Ok((x, y, z)) => {
                // Convert to g (for ±2g range, divide by 16384)
                let accel_x = x as f32 / 16384.0;
                let accel_y = y as f32 / 16384.0;
                let accel_z = z as f32 / 16384.0;
                info!(
                    "Accel - X: {} g, Y: {} g, Z: {} g",
                    accel_x, accel_y, accel_z
                );
                info!("Accel - X: {}, Y: {}, Z: {} (raw)", x, y, z);
            }
            Err(e) => {
                warn!("Failed to read accelerometer: {:?}", e);
            }
        }

        // Read gyroscope data
        match read_gyroscope(&mut i2c) {
            Ok((x, y, z)) => {
                // Convert to degrees per second (for ±250°/s range, divide by 131)
                let gyro_x = x as f32 / 131.0;
                let gyro_y = y as f32 / 131.0;
                let gyro_z = z as f32 / 131.0;
                info!(
                    "Gyro  - X: {} °/s, Y: {} °/s, Z: {} °/s",
                    gyro_x, gyro_y, gyro_z
                );
                info!("Gyro  - X: {}, Y: {}, Z: {} (raw)", x, y, z);
            }
            Err(e) => {
                warn!("Failed to read gyroscope: {:?}", e);
            }
        }

        // Read temperature data
        match read_temperature(&mut i2c) {
            Ok(temp_raw) => {
                // Temperature = (TEMP_OUT / 340.0) + 35.0
                let temp_c = (temp_raw as f32 / 340.0) + 35.0;
                info!("Temp  - {} °C (raw: {})", temp_c, temp_raw);
            }
            Err(e) => {
                warn!("Failed to read temperature: {:?}", e);
            }
        }

        info!("---");

        // Wait 100ms before next reading (more frequent traffic for oscilloscope)
        Timer::after_millis(100).await;
    }
}
