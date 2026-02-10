import { invoke } from '@tauri-apps/api/core';
import type { PortInfo, AHT20Data } from '../types';

/**
 * List available serial ports
 */
export async function listPorts(): Promise<PortInfo[]> {
  return await invoke<PortInfo[]>('list_ports');
}

/**
 * Connect to a serial port
 */
export async function connect(port: string): Promise<void> {
  await invoke('connect', { port });
}

/**
 * Disconnect from the current port
 */
export async function disconnect(): Promise<void> {
  await invoke('disconnect');
}

/**
 * Get the currently connected port
 */
export async function getConnectedPort(): Promise<string | null> {
  return await invoke<string | null>('get_connected_port');
}

/**
 * Check if the device is still connected and responding
 */
export async function checkConnection(): Promise<boolean> {
  return await invoke<boolean>('check_connection');
}

/**
 * Write data to an I2C device
 */
export async function i2cWrite(
  addr: number,
  register: number,
  data: number[]
): Promise<number> {
  return await invoke<number>('i2c_write', { addr, register, data });
}

/**
 * Read data from an I2C device
 */
export async function i2cRead(
  addr: number,
  register: number,
  length: number
): Promise<number[]> {
  return await invoke<number[]>('i2c_read', { addr, register, length });
}

/**
 * Read temperature and humidity from AHT20 sensor
 */
export async function readAht20(): Promise<AHT20Data> {
  return await invoke<AHT20Data>('read_aht20');
}

/**
 * Scan the I2C bus for devices
 */
export async function i2cScan(): Promise<number[]> {
  return await invoke<number[]>('i2c_scan');
}

/**
 * Write data to UART
 */
export async function uartWrite(data: number[]): Promise<number> {
  return await invoke<number>('uart_write', { data });
}

/**
 * Read data from UART
 * @param maxLength Maximum number of bytes to read (1-32)
 * @param timeoutMs Timeout in milliseconds (0 for non-blocking)
 */
export async function uartRead(
  maxLength: number,
  timeoutMs: number
): Promise<number[]> {
  return await invoke<number[]>('uart_read', { maxLength, timeoutMs });
}

/**
 * Convert a number to hex string
 */
export function toHex(num: number, padding: number = 2): string {
  return '0x' + num.toString(16).toUpperCase().padStart(padding, '0');
}

/**
 * Parse hex string to number
 */
export function parseHex(hex: string): number {
  const cleaned = hex.trim().toLowerCase().replace(/^0x/, '');
  return parseInt(cleaned, 16);
}

/**
 * Convert bytes array to hex string
 */
export function bytesToHex(bytes: number[]): string {
  return bytes.map(b => toHex(b, 2)).join(' ');
}

/**
 * Convert bytes array to ASCII string
 */
export function bytesToAscii(bytes: number[]): string {
  return bytes.map(b => (b >= 32 && b <= 126) ? String.fromCharCode(b) : '.').join('');
}

/**
 * Convert bytes array to decimal string
 */
export function bytesToDecimal(bytes: number[]): string {
  return bytes.join(', ');
}

/**
 * Convert bytes array to binary string
 */
export function bytesToBinary(bytes: number[]): string {
  return bytes.map(b => b.toString(2).padStart(8, '0')).join(' ');
}
