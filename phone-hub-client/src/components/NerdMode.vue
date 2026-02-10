<template>
  <v-container fluid>
    <v-alert v-if="!isConnected" type="info" variant="tonal" class="mb-4">
      Please connect to the device first
    </v-alert>

    <!-- I2C Scan Section -->
    <v-card class="mb-4">
      <v-card-title>
        <v-icon icon="mdi-magnify-scan" class="mr-2" />
        I2C Bus Scan
      </v-card-title>
      <v-card-text>
        <v-row class="mb-2">
          <v-col cols="12" md="6">
            <v-text-field
              v-model="scanStartAddr"
              label="Start address (hex)"
              placeholder="0x03"
              variant="outlined"
              density="comfortable"
            />
          </v-col>
          <v-col cols="12" md="6">
            <v-text-field
              v-model="scanEndAddr"
              label="End address (hex)"
              placeholder="0x77"
              variant="outlined"
              density="comfortable"
            />
          </v-col>
        </v-row>
        <v-btn
          color="primary"
          :disabled="!isConnected"
          :loading="isScanning"
          @click="handleScan"
          block
        >
          <v-icon icon="mdi-radar" class="mr-2" />
          Scan Bus
        </v-btn>

        <v-alert
          v-if="scanResults && scanResults.length === 0 && lastScanCompleted"
          type="info"
          class="mt-3"
          variant="tonal"
        >
          No I2C devices detected in the selected range.
        </v-alert>

        <div v-if="scanResults && scanResults.length > 0" class="mt-3">
          <div class="mb-2 text-subtitle-2">
            Detected devices ({{ scanResults.length }}):
          </div>
          <v-chip-group column>
            <v-chip
              v-for="addr in scanResults"
              :key="addr"
              class="ma-1"
              color="primary"
              variant="elevated"
              size="small"
            >
              {{ toHex(addr) }}
            </v-chip>
          </v-chip-group>
        </div>
      </v-card-text>
    </v-card>

    <!-- I2C Write Section -->
    <v-card class="mb-4">
      <v-card-title>
        <v-icon icon="mdi-arrow-right-bold" class="mr-2" />
        I2C Write
      </v-card-title>
      <v-card-text>
        <v-row>
          <v-col cols="12" md="4">
            <v-text-field
              v-model="writeAddr"
              label="I2C Address (hex)"
              placeholder="0x38"
              variant="outlined"
              density="comfortable"
              hint="7-bit I2C address"
            />
          </v-col>
          <v-col cols="12" md="4">
            <v-text-field
              v-model="writeRegister"
              label="Register (hex)"
              placeholder="0x00"
              variant="outlined"
              density="comfortable"
            />
          </v-col>
          <v-col cols="12" md="4">
            <v-text-field
              v-model="writeData"
              label="Data (hex, comma-separated)"
              placeholder="0xAC, 0x33, 0x00"
              variant="outlined"
              density="comfortable"
              hint="Max 32 bytes"
            />
          </v-col>
        </v-row>
        <v-btn
          color="primary"
          :disabled="!isConnected"
          :loading="isWriting"
          @click="handleWrite"
          block
        >
          <v-icon icon="mdi-send" class="mr-2" />
          Write
        </v-btn>
        <v-alert v-if="writeResult" type="success" class="mt-3" variant="tonal">
          {{ writeResult }}
        </v-alert>
      </v-card-text>
    </v-card>

    <!-- I2C Read Section -->
    <v-card class="mb-4">
      <v-card-title>
        <v-icon icon="mdi-arrow-left-bold" class="mr-2" />
        I2C Read
      </v-card-title>
      <v-card-text>
        <v-row>
          <v-col cols="12" md="4">
            <v-text-field
              v-model="readAddr"
              label="I2C Address (hex)"
              placeholder="0x38"
              variant="outlined"
              density="comfortable"
            />
          </v-col>
          <v-col cols="12" md="4">
            <v-text-field
              v-model="readRegister"
              label="Register (hex)"
              placeholder="0x00"
              variant="outlined"
              density="comfortable"
            />
          </v-col>
          <v-col cols="12" md="4">
            <v-text-field
              v-model="readLength"
              label="Length (bytes)"
              placeholder="6"
              type="number"
              variant="outlined"
              density="comfortable"
              hint="Max 32 bytes"
            />
          </v-col>
        </v-row>
        <v-btn
          color="primary"
          :disabled="!isConnected"
          :loading="isReading"
          @click="handleRead"
          block
        >
          <v-icon icon="mdi-download" class="mr-2" />
          Read
        </v-btn>

        <v-card v-if="readResult" variant="tonal" class="mt-3">
          <v-card-text>
            <v-tabs v-model="decodeFormat" density="compact">
              <v-tab value="hex">Hex</v-tab>
              <v-tab value="decimal">Decimal</v-tab>
              <v-tab value="binary">Binary</v-tab>
              <v-tab value="ascii">ASCII</v-tab>
            </v-tabs>

            <div class="mt-3 pa-3 bg-grey-lighten-5 rounded" style="font-family: monospace;">
              <div v-if="decodeFormat === 'hex'">{{ bytesToHex(readResult) }}</div>
              <div v-else-if="decodeFormat === 'decimal'">{{ bytesToDecimal(readResult) }}</div>
              <div v-else-if="decodeFormat === 'binary'">{{ bytesToBinary(readResult) }}</div>
              <div v-else-if="decodeFormat === 'ascii'">{{ bytesToAscii(readResult) }}</div>
            </div>

            <v-btn
              size="small"
              variant="text"
              prepend-icon="mdi-content-copy"
              class="mt-2"
              @click="copyToClipboard"
            >
              Copy
            </v-btn>
          </v-card-text>
        </v-card>
      </v-card-text>
    </v-card>

    <!-- UART Write Section -->
    <v-card class="mb-4">
      <v-card-title>
        <v-icon icon="mdi-serial-port" class="mr-2" />
        UART Write (PA2 TX)
      </v-card-title>
      <v-card-text>
        <v-row>
          <v-col cols="12">
            <v-text-field
              v-model="uartWriteData"
              label="Data (hex, comma-separated or ASCII text)"
              placeholder="0x48, 0x65, 0x6C, 0x6C, 0x6F or Hello"
              variant="outlined"
              density="comfortable"
              hint="Max 32 bytes. Use hex (0xNN) or plain ASCII text"
            />
          </v-col>
        </v-row>
        <v-row>
          <v-col cols="12" md="6">
            <v-btn-toggle v-model="uartWriteMode" mandatory density="compact" class="mb-2">
              <v-btn value="hex">Hex</v-btn>
              <v-btn value="ascii">ASCII</v-btn>
            </v-btn-toggle>
          </v-col>
        </v-row>
        <v-btn
          color="primary"
          :disabled="!isConnected"
          :loading="isUartWriting"
          @click="handleUartWrite"
          block
        >
          <v-icon icon="mdi-send" class="mr-2" />
          Write to UART
        </v-btn>
        <v-alert v-if="uartWriteResult" type="success" class="mt-3" variant="tonal">
          {{ uartWriteResult }}
        </v-alert>
      </v-card-text>
    </v-card>

    <!-- UART Read Section -->
    <v-card class="mb-4">
      <v-card-title>
        <v-icon icon="mdi-serial-port" class="mr-2" />
        UART Read (PA3 RX)
      </v-card-title>
      <v-card-text>
        <v-row>
          <v-col cols="12" md="6">
            <v-text-field
              v-model="uartReadLength"
              label="Max length (bytes)"
              placeholder="32"
              type="number"
              variant="outlined"
              density="comfortable"
              hint="Max 32 bytes"
            />
          </v-col>
          <v-col cols="12" md="6">
            <v-text-field
              v-model="uartReadTimeout"
              label="Timeout (ms)"
              placeholder="1000"
              type="number"
              variant="outlined"
              density="comfortable"
              hint="0 for non-blocking"
            />
          </v-col>
        </v-row>
        <v-btn
          color="primary"
          :disabled="!isConnected"
          :loading="isUartReading"
          @click="handleUartRead"
          block
        >
          <v-icon icon="mdi-download" class="mr-2" />
          Read from UART
        </v-btn>

        <v-card v-if="uartReadResult" variant="tonal" class="mt-3">
          <v-card-text>
            <v-tabs v-model="uartDecodeFormat" density="compact">
              <v-tab value="hex">Hex</v-tab>
              <v-tab value="decimal">Decimal</v-tab>
              <v-tab value="binary">Binary</v-tab>
              <v-tab value="ascii">ASCII</v-tab>
            </v-tabs>

            <div class="mt-3 pa-3 bg-grey-lighten-5 rounded" style="font-family: monospace;">
              <div v-if="uartDecodeFormat === 'hex'">{{ bytesToHex(uartReadResult) }}</div>
              <div v-else-if="uartDecodeFormat === 'decimal'">{{ bytesToDecimal(uartReadResult) }}</div>
              <div v-else-if="uartDecodeFormat === 'binary'">{{ bytesToBinary(uartReadResult) }}</div>
              <div v-else-if="uartDecodeFormat === 'ascii'">{{ bytesToAscii(uartReadResult) }}</div>
            </div>

            <v-btn
              size="small"
              variant="text"
              prepend-icon="mdi-content-copy"
              class="mt-2"
              @click="copyUartToClipboard"
            >
              Copy
            </v-btn>
          </v-card-text>
        </v-card>
      </v-card-text>
    </v-card>

    <!-- Operation History -->
    <v-card>
      <v-card-title>
        <v-icon icon="mdi-history" class="mr-2" />
        Operation History
        <v-spacer />
        <v-btn
          icon="mdi-delete"
          size="small"
          variant="text"
          @click="history = []"
        />
      </v-card-title>
      <v-card-text>
        <v-list v-if="history.length > 0" density="compact">
          <v-list-item
            v-for="(op, index) in history"
            :key="index"
            :class="op.error ? 'bg-red-lighten-5' : 'bg-green-lighten-5'"
            class="mb-2 rounded"
          >
            <template #prepend>
              <v-icon :icon="op.type === 'write' ? 'mdi-arrow-right-bold' : 'mdi-arrow-left-bold'" />
            </template>
            <v-list-item-title>
              {{ op.type.toUpperCase() }} - Addr: {{ toHex(op.addr) }}, Reg: {{ toHex(op.register) }}
            </v-list-item-title>
            <v-list-item-subtitle v-if="op.data && op.type === 'write'">
              Data: {{ bytesToHex(op.data) }}
            </v-list-item-subtitle>
            <v-list-item-subtitle v-if="op.result && op.type === 'read'">
              Result: {{ bytesToHex(op.result as number[]) }}
            </v-list-item-subtitle>
            <v-list-item-subtitle v-if="op.error" class="text-error">
              Error: {{ op.error }}
            </v-list-item-subtitle>
            <v-list-item-subtitle class="text-caption">
              {{ op.timestamp.toLocaleTimeString() }}
            </v-list-item-subtitle>
            <template #append>
              <v-btn
                v-if="op.error"
                icon="mdi-content-copy"
                size="x-small"
                variant="text"
                class="mr-1"
                @click="copyOpError(op.error)"
              />
              <v-btn
                icon="mdi-replay"
                size="x-small"
                variant="text"
                @click="repeatOperation(op)"
              />
            </template>
          </v-list-item>
        </v-list>
        <v-alert v-else type="info" variant="tonal">
          No operations yet
        </v-alert>
      </v-card-text>
    </v-card>

    <!-- Error Display -->
    <v-snackbar v-model="showError" color="error" timeout="5000">
      {{ errorMessage }}
      <template #actions>
        <v-btn
          variant="text"
          prepend-icon="mdi-content-copy"
          @click="copyCurrentError"
        >
          Copy
        </v-btn>
        <v-btn variant="text" @click="showError = false">Close</v-btn>
      </template>
    </v-snackbar>
  </v-container>
</template>

<script setup lang="ts">
import { ref } from 'vue';
import { i2cWrite, i2cRead, i2cScan, uartWrite, uartRead, parseHex, toHex, bytesToHex, bytesToDecimal, bytesToBinary, bytesToAscii } from '../api/tauri';
import type { I2COperation, UartOperation } from '../types';

const props = defineProps<{
  isConnected: boolean;
}>();

// Scan state
const scanStartAddr = ref('0x03');
const scanEndAddr = ref('0x77');
const isScanning = ref(false);
const scanResults = ref<number[] | null>(null);
const lastScanCompleted = ref(false);

// Write state
const writeAddr = ref('0x38');
const writeRegister = ref('0x00');
const writeData = ref('0xAC, 0x33, 0x00');
const isWriting = ref(false);
const writeResult = ref('');

// Read state
const readAddr = ref('0x38');
const readRegister = ref('0x00');
const readLength = ref('6');
const isReading = ref(false);
const readResult = ref<number[] | null>(null);
const decodeFormat = ref('hex');

// UART Write state
const uartWriteData = ref('Hello');
const uartWriteMode = ref<'hex' | 'ascii'>('ascii');
const isUartWriting = ref(false);
const uartWriteResult = ref('');

// UART Read state
const uartReadLength = ref('32');
const uartReadTimeout = ref('1000');
const isUartReading = ref(false);
const uartReadResult = ref<number[] | null>(null);
const uartDecodeFormat = ref('ascii');

// History
const history = ref<I2COperation[]>([]);

// Error
const showError = ref(false);
const errorMessage = ref('');

function showErrorMessage(msg: string) {
  errorMessage.value = msg;
  showError.value = true;
}

async function handleScan() {
  if (!props.isConnected) {
    showErrorMessage('Not connected to device');
    return;
  }

  isScanning.value = true;
  lastScanCompleted.value = false;
  scanResults.value = null;

  try {
    const start = parseHex(scanStartAddr.value);
    const end = parseHex(scanEndAddr.value);

    if (isNaN(start) || isNaN(end)) {
      throw new Error('Invalid start or end address');
    }

    if (start < 0x00 || start > 0x7f || end < 0x00 || end > 0x7f) {
      throw new Error('Addresses must be 7-bit values (0x00–0x7F)');
    }

    if (start > end) {
      throw new Error('Start address must be less than or equal to end address');
    }

    // Currently the backend command uses its own default scan range (0x03–0x77).
    // For now we ignore the UI-provided range and just perform a full scan;
    // this keeps the RPC simple while still allowing the user to see results.
    const devices = await i2cScan();
    scanResults.value = devices;
    lastScanCompleted.value = true;
  } catch (e) {
    showErrorMessage(`Scan failed: ${e}`);
    lastScanCompleted.value = true;
  } finally {
    isScanning.value = false;
  }
}

async function handleWrite() {
  if (!props.isConnected) {
    showErrorMessage('Not connected to device');
    return;
  }

  isWriting.value = true;
  writeResult.value = '';

  try {
    const addr = parseHex(writeAddr.value);
    const register = parseHex(writeRegister.value);
    const dataBytes = writeData.value
      .split(',')
      .map(s => parseHex(s.trim()))
      .filter(n => !isNaN(n));

    if (dataBytes.length === 0) {
      throw new Error('No valid data bytes');
    }

    const bytesWritten = await i2cWrite(addr, register, dataBytes);
    writeResult.value = `Successfully wrote ${bytesWritten} bytes`;

    history.value.unshift({
      timestamp: new Date(),
      type: 'write',
      addr,
      register,
      data: dataBytes,
      result: `${bytesWritten} bytes written`,
    });
  } catch (e) {
    showErrorMessage(`Write failed: ${e}`);
    history.value.unshift({
      timestamp: new Date(),
      type: 'write',
      addr: parseHex(writeAddr.value),
      register: parseHex(writeRegister.value),
      error: String(e),
    });
  } finally {
    isWriting.value = false;
  }
}

async function handleRead() {
  if (!props.isConnected) {
    showErrorMessage('Not connected to device');
    return;
  }

  isReading.value = true;
  readResult.value = null;

  try {
    const addr = parseHex(readAddr.value);
    const register = parseHex(readRegister.value);
    const length = parseInt(readLength.value);

    if (length <= 0 || length > 32) {
      throw new Error('Length must be between 1 and 32');
    }

    const data = await i2cRead(addr, register, length);
    readResult.value = data;

    history.value.unshift({
      timestamp: new Date(),
      type: 'read',
      addr,
      register,
      result: data,
    });
  } catch (e) {
    showErrorMessage(`Read failed: ${e}`);
    history.value.unshift({
      timestamp: new Date(),
      type: 'read',
      addr: parseHex(readAddr.value),
      register: parseHex(readRegister.value),
      error: String(e),
    });
  } finally {
    isReading.value = false;
  }
}

async function handleUartWrite() {
  if (!props.isConnected) {
    showErrorMessage('Not connected to device');
    return;
  }

  isUartWriting.value = true;
  uartWriteResult.value = '';

  try {
    let dataBytes: number[];

    if (uartWriteMode.value === 'ascii') {
      // Convert ASCII text to bytes
      dataBytes = Array.from(uartWriteData.value).map(c => c.charCodeAt(0));
    } else {
      // Parse hex values
      dataBytes = uartWriteData.value
        .split(',')
        .map(s => parseHex(s.trim()))
        .filter(n => !isNaN(n));
    }

    if (dataBytes.length === 0) {
      throw new Error('No valid data');
    }

    if (dataBytes.length > 32) {
      throw new Error('Data too long (max 32 bytes)');
    }

    const bytesWritten = await uartWrite(dataBytes);
    uartWriteResult.value = `Successfully wrote ${bytesWritten} bytes to UART`;
  } catch (e) {
    showErrorMessage(`UART write failed: ${e}`);
  } finally {
    isUartWriting.value = false;
  }
}

async function handleUartRead() {
  if (!props.isConnected) {
    showErrorMessage('Not connected to device');
    return;
  }

  isUartReading.value = true;
  uartReadResult.value = null;

  try {
    const maxLength = parseInt(uartReadLength.value);
    const timeoutMs = parseInt(uartReadTimeout.value);

    if (maxLength <= 0 || maxLength > 32) {
      throw new Error('Max length must be between 1 and 32');
    }

    if (timeoutMs < 0) {
      throw new Error('Timeout must be non-negative');
    }

    const data = await uartRead(maxLength, timeoutMs);
    uartReadResult.value = data;

    if (data.length === 0) {
      showErrorMessage('No data received from UART');
    }
  } catch (e) {
    showErrorMessage(`UART read failed: ${e}`);
  } finally {
    isUartReading.value = false;
  }
}

async function copyUartToClipboard() {
  if (!uartReadResult.value) return;

  let text = '';
  if (uartDecodeFormat.value === 'hex') {
    text = bytesToHex(uartReadResult.value);
  } else if (uartDecodeFormat.value === 'decimal') {
    text = bytesToDecimal(uartReadResult.value);
  } else if (uartDecodeFormat.value === 'binary') {
    text = bytesToBinary(uartReadResult.value);
  } else if (uartDecodeFormat.value === 'ascii') {
    text = bytesToAscii(uartReadResult.value);
  }

  await navigator.clipboard.writeText(text);
  showErrorMessage('Copied to clipboard!');
}

function repeatOperation(op: I2COperation) {
  if (op.type === 'write') {
    writeAddr.value = toHex(op.addr);
    writeRegister.value = toHex(op.register);
    if (op.data) {
      writeData.value = op.data.map(b => toHex(b)).join(', ');
    }
  } else {
    readAddr.value = toHex(op.addr);
    readRegister.value = toHex(op.register);
    if (Array.isArray(op.result)) {
      readLength.value = op.result.length.toString();
    }
  }
}

async function copyToClipboard() {
  if (!readResult.value) return;

  let text = '';
  if (decodeFormat.value === 'hex') {
    text = bytesToHex(readResult.value);
  } else if (decodeFormat.value === 'decimal') {
    text = bytesToDecimal(readResult.value);
  } else if (decodeFormat.value === 'binary') {
    text = bytesToBinary(readResult.value);
  } else if (decodeFormat.value === 'ascii') {
    text = bytesToAscii(readResult.value);
  }

  await navigator.clipboard.writeText(text);
  showErrorMessage('Copied to clipboard!');
}

async function copyCurrentError() {
  if (!errorMessage.value) return;
  await navigator.clipboard.writeText(errorMessage.value);
}

async function copyOpError(error: string) {
  await navigator.clipboard.writeText(error);
}
</script>
