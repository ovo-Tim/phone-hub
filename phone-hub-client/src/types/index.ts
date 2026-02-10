export interface PortInfo {
  port_name: string;
  port_type?: string;
  manufacturer?: string;
  product?: string;
}

export interface AHT20Data {
  temperature: number; // in Celsius
  humidity: number;    // in percent
}

export interface I2CWriteParams {
  addr: number;       // 7-bit I2C address
  register: number;   // Register address
  data: number[];     // Data bytes to write
}

export interface I2CReadParams {
  addr: number;       // 7-bit I2C address
  register: number;   // Register address
  length: number;     // Number of bytes to read
}

export interface I2COperation {
  timestamp: Date;
  type: 'read' | 'write';
  addr: number;
  register: number;
  data?: number[];
  result?: number[] | string;
  error?: string;
}

export interface UartOperation {
  timestamp: Date;
  type: 'read' | 'write';
  data?: number[];
  result?: number[] | string;
  error?: string;
}
