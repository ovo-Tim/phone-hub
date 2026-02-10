# Phone Hub
This is a USBC hub to I2C, SPI, and UART devices for your phone and computers. It aims to help you customize your phone and computers by allowing you to connect to any I2C, SPI, and UART devices. If you see your phone as a brain, this hub can give it another hand.

For ordinary users, we provide you our pre-made plugins, with built-in support, like temperature sensors(AHT-20).

![](./img.png)

⚠️ This project is still developing.

## How Does It Work?
This hub contains a microcontroller(stm32l053r8), which communicates with your phone through USBC Full-speed, and communicate with your other devices through I2C, SPI, and UART.

For the MCU side, we use [embassy-rs](https://github.com/embassy-rs/embassy) to build the firmware and [postcard-rpc](https://github.com/jamesmunns/postcard) to expose the API to the phone. For the phone side, we use [Tauri](https://tauri.app/) with [tauri-plugin-serialplugin](https://github.com/s00d/tauri-plugin-serialplugin/), and [vuetify](https://vuetifyjs.com/) to build the app for all platforms.

### About the UI design
We want not only tech nerds can benefit from this hub, but also ordinary users. So by default, we provide you a friendly UI for our pre-made plugins. For example, you can directly read the temperature from the AHT-20 sensor with one click.

Also, we provide a "Nerd Mode", which allows you to:
- Scan the I2C bus for connected devices
- Write and read data to/from any I2C address and decode them in different ways
- Write and read data to/from the UART port (PA2 TX, PA3 RX at 115200 baud)