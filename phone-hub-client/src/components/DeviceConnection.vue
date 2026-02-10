<template>
  <v-card>
    <v-card-title>
      <v-icon icon="mdi-usb" class="mr-2" />
      Device Connection
    </v-card-title>
    <v-card-text>
      <v-row align="center" class="mb-2">
        <v-col cols="8">
          <v-select
            v-model="selectedPort"
            :items="ports"
            item-title="port_name"
            item-value="port_name"
            label="Serial Port"
            :disabled="isConnected"
            density="comfortable"
            variant="outlined"
          >
            <template #item="{ props, item }">
              <v-list-item
                v-bind="props"
                :subtitle="item.raw.port_type || 'Unknown Type'"
              />
            </template>
          </v-select>
        </v-col>
        <v-col cols="4">
          <v-btn
            :icon="'mdi-refresh'"
            :loading="isRefreshing"
            :disabled="isConnected"
            @click="refreshPorts"
            variant="tonal"
          />
        </v-col>
      </v-row>

      <v-btn
        v-if="!isConnected"
        color="primary"
        block
        :disabled="!selectedPort"
        :loading="isConnecting"
        @click="handleConnect"
      >
        <v-icon icon="mdi-connection" class="mr-2" />
        Connect
      </v-btn>

      <v-btn
        v-else
        color="error"
        block
        :loading="isDisconnecting"
        @click="handleDisconnect"
      >
        <v-icon icon="mdi-close-network" class="mr-2" />
        Disconnect
      </v-btn>

      <v-chip
        v-if="isConnected"
        color="success"
        class="mt-3"
        prepend-icon="mdi-check-circle"
        block
      >
        Connected to {{ connectedPort }}
      </v-chip>

      <v-alert
        v-if="error"
        type="error"
        class="mt-3"
        closable
        @click:close="error = ''"
      >
        {{ error }}
      </v-alert>
    </v-card-text>
  </v-card>
</template>

<script setup lang="ts">
import { ref, onMounted, onBeforeUnmount, watch } from 'vue';
import { listPorts, connect, disconnect, getConnectedPort, checkConnection } from '../api/tauri';
import type { PortInfo } from '../types';

const emit = defineEmits<{
  connectionChange: [connected: boolean];
}>();

const ports = ref<PortInfo[]>([]);
const selectedPort = ref<string>('');
const connectedPort = ref<string>('');
const isConnected = ref(false);
const isRefreshing = ref(false);
const isConnecting = ref(false);
const isDisconnecting = ref(false);
const error = ref('');

// Connection monitoring
let connectionCheckInterval: number | null = null;
const CONNECTION_CHECK_INTERVAL = 3000; // Check every 3 seconds
const MAX_CONSECUTIVE_FAILURES = 3;     // Require 3 failures before declaring lost
const MAX_RECONNECT_ATTEMPTS = 5;
const RECONNECT_DELAY_MS = 2000;
let consecutiveFailures = 0;
let isReconnecting = false;

async function refreshPorts() {
  isRefreshing.value = true;
  error.value = '';
  try {
    ports.value = await listPorts();
    if (ports.value.length === 0) {
      error.value = 'No serial ports found. Make sure the device is connected.';
    } else if (ports.value.length === 1) {
      selectedPort.value = ports.value[0].port_name;
    }
  } catch (e) {
    error.value = `Failed to list ports: ${e}`;
  } finally {
    isRefreshing.value = false;
  }
}

async function handleConnect() {
  if (!selectedPort.value) return;

  isConnecting.value = true;
  error.value = '';
  try {
    await connect(selectedPort.value);
    connectedPort.value = selectedPort.value;
    isConnected.value = true;
    emit('connectionChange', true);
    startConnectionMonitoring();
  } catch (e) {
    error.value = `Failed to connect: ${e}`;
    isConnected.value = false;
  } finally {
    isConnecting.value = false;
  }
}

async function handleDisconnect() {
  stopConnectionMonitoring();
  isDisconnecting.value = true;
  error.value = '';
  try {
    await disconnect();
    isConnected.value = false;
    connectedPort.value = '';
    emit('connectionChange', false);
  } catch (e) {
    error.value = `Failed to disconnect: ${e}`;
  } finally {
    isDisconnecting.value = false;
  }
}

async function checkInitialConnection() {
  try {
    const port = await getConnectedPort();
    if (port) {
      isConnected.value = true;
      connectedPort.value = port;
      selectedPort.value = port;
      startConnectionMonitoring();
    }
  } catch (e) {
    console.error('Failed to check connection:', e);
  }
}

function startConnectionMonitoring() {
  if (connectionCheckInterval !== null) {
    return; // Already monitoring
  }

  consecutiveFailures = 0;

  connectionCheckInterval = window.setInterval(async () => {
    if (!isConnected.value || isReconnecting) {
      return;
    }

    try {
      const stillConnected = await checkConnection();
      if (stillConnected) {
        consecutiveFailures = 0;
        return;
      }

      // Increment failure counter — don't disconnect on a single glitch
      consecutiveFailures++;
      console.warn(`Health check failed (${consecutiveFailures}/${MAX_CONSECUTIVE_FAILURES})`);

      if (consecutiveFailures < MAX_CONSECUTIVE_FAILURES) {
        return;
      }

      // Connection confirmed lost — attempt auto-reconnect
      console.warn('Connection lost, attempting auto-reconnect...');
      stopConnectionMonitoring();
      isConnected.value = false;
      emit('connectionChange', false);

      // Clean up backend state
      try {
        await disconnect();
      } catch (e) {
        console.error('Error cleaning up after connection loss:', e);
      }

      await attemptReconnect();
    } catch (e) {
      console.error('Error checking connection:', e);
    }
  }, CONNECTION_CHECK_INTERVAL);
}

async function attemptReconnect() {
  if (isReconnecting || !connectedPort.value) return;

  isReconnecting = true;
  const port = connectedPort.value;
  error.value = 'Connection lost. Reconnecting...';

  for (let attempt = 1; attempt <= MAX_RECONNECT_ATTEMPTS; attempt++) {
    console.log(`Reconnect attempt ${attempt}/${MAX_RECONNECT_ATTEMPTS} to ${port}`);
    try {
      await connect(port);
      // Success
      isConnected.value = true;
      error.value = '';
      emit('connectionChange', true);
      startConnectionMonitoring();
      console.log('Reconnected successfully');
      isReconnecting = false;
      return;
    } catch (e) {
      console.warn(`Reconnect attempt ${attempt} failed:`, e);
      if (attempt < MAX_RECONNECT_ATTEMPTS) {
        await new Promise(r => setTimeout(r, RECONNECT_DELAY_MS));
      }
    }
  }

  // All attempts failed
  isReconnecting = false;
  connectedPort.value = '';
  error.value = 'Connection lost. Could not reconnect automatically. Please reconnect manually.';
}

function stopConnectionMonitoring() {
  if (connectionCheckInterval !== null) {
    clearInterval(connectionCheckInterval);
    connectionCheckInterval = null;
  }
  consecutiveFailures = 0;
}

onMounted(async () => {
  await checkInitialConnection();
  await refreshPorts();
});

onBeforeUnmount(() => {
  stopConnectionMonitoring();
});
</script>
