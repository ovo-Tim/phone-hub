# Phone Hub Client

A cross-platform desktop and mobile application for the Phone Hub device. Built with Tauri, Vue 3, and Vuetify to provide a friendly interface for interacting with I2C, SPI, and UART devices connected through the Phone Hub.

![](./image.png)

## Overview

The Phone Hub Client is the user-facing application that communicates with the Phone Hub hardware device. It provides:

- **User-Friendly Interface**: Pre-made plugins with one-click functionality for supported devices (e.g., AHT-20 temperature sensor)
- **Nerd Mode**: Advanced mode for power users to directly interact with hardware protocols
  - Scan I2C bus for connected devices
  - Write/read data to/from any I2C address with multiple decoding options
  - UART communication (PA2 TX, PA3 RX at 115200 baud)

## Tech Stack

### Frontend
- **Vue 3**: Progressive JavaScript framework
- **Vuetify**: Material Design component framework
- **Vite**: Fast build tool and dev server
- **TypeScript**: Type-safe JavaScript

### Backend (Tauri)
- **Tauri 2**: Lightweight desktop/mobile app framework
- **tauri-plugin-serialplugin**: USB serial communication
- **postcard**: Binary serialization for efficient protocol communication
- **phone-hub-protocol**: Shared protocol definitions with firmware

## Prerequisites

- **Node.js** (v18 or higher recommended)
- **pnpm**: Fast, disk space efficient package manager
- **Rust** (latest stable): Required for Tauri
- **Platform-specific dependencies**:
  - **macOS**: Xcode Command Line Tools
  - **Linux**: webkit2gtk, libayatana-appindicator3, and other dependencies (see [Tauri prerequisites](https://tauri.app/v2/guides/prerequisites))
  - **Windows**: Microsoft Visual Studio C++ Build Tools

## Getting Started

### Installation

1. Install pnpm if you haven't already:
```bash
npm install -g pnpm
```

2. Install dependencies:
```bash
pnpm install
```

### Development

Run the app in development mode with hot-reload:

```bash
pnpm tauri dev
```

This will:
1. Start the Vite dev server on `http://localhost:1420`
2. Launch the Tauri app with the frontend loaded
3. Enable hot-module replacement for fast development

### Building

Build the production app for your platform:

```bash
pnpm tauri build
```

The built application will be available in `src-tauri/target/release/bundle/`.

## Project Structure

```
phone-hub-client/
├── src/                    # Vue frontend source
│   ├── api/               # API communication layer
│   ├── components/        # Vue components
│   ├── plugins/           # Vuetify and other plugins
│   ├── types/             # TypeScript type definitions
│   ├── App.vue           # Root Vue component
│   └── main.ts           # Frontend entry point
├── src-tauri/             # Tauri backend (Rust)
│   ├── src/              # Rust source code
│   ├── icons/            # App icons
│   ├── Cargo.toml        # Rust dependencies
│   ├── tauri.conf.json   # Tauri configuration
│   └── build.rs          # Build script
├── public/               # Static assets
├── index.html           # HTML entry point
├── vite.config.ts       # Vite configuration
├── package.json         # Node dependencies and scripts
└── tsconfig.json        # TypeScript configuration
```

## Available Scripts

- `pnpm dev` - Start Vite dev server (frontend only)
- `pnpm build` - Build Vue app for production
- `pnpm preview` - Preview production build
- `pnpm tauri dev` - Run Tauri app in development mode
- `pnpm tauri build` - Build production app bundle

## Communication Protocol

The client communicates with the Phone Hub firmware using:
- **USB Serial**: Through tauri-plugin-serialplugin
- **postcard-rpc**: Binary protocol with `phone-hub-protocol` crate
- The protocol is defined in `../../firmware/protocol` and shared between client and firmware

## Features

### User Mode
- Quick access to pre-configured device plugins
- One-click operations (e.g., read temperature from AHT-20)
- Visual data presentation

### Nerd Mode
- **I2C Scanner**: Detect all connected I2C devices on the bus
- **Raw I2C Communication**:
  - Write to any I2C address
  - Read from any I2C register
  - Multiple data decoding formats
- **UART Terminal**:
  - Direct serial communication
  - 115200 baud rate
  - TX: PA2, RX: PA3

## Platform Support

Thanks to Tauri, the app can be built for:
- macOS (Intel & Apple Silicon)
- Windows
- Linux
- iOS (with additional setup)
- Android (with additional setup)
