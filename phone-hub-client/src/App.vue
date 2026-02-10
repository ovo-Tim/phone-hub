<script setup lang="ts">
import { ref } from "vue";
import { useTheme } from 'vuetify';
import DeviceConnection from "./components/DeviceConnection.vue";
import ModeSelector from "./components/ModeSelector.vue";
import AHT20Sensor from "./components/plugins/AHT20Sensor.vue";
import NerdMode from "./components/NerdMode.vue";

const theme = useTheme();
const isConnected = ref(false);
const currentMode = ref<'normal' | 'nerd'>('normal');

function toggleTheme() {
  theme.global.name.value = theme.global.current.value.dark ? 'light' : 'dark';
}

function handleConnectionChange(connected: boolean) {
  isConnected.value = connected;
}

function handleModeChange(mode: 'normal' | 'nerd') {
  currentMode.value = mode;
}
</script>

<template>
  <v-app>
    <v-app-bar color="primary" prominent>
      <v-app-bar-title class="text-h5 font-weight-bold">
        <v-icon icon="mdi-usb-port" class="mr-2" />
        Phone Hub
      </v-app-bar-title>

      <v-spacer />

      <v-chip
        v-if="isConnected"
        color="success"
        variant="elevated"
        prepend-icon="mdi-check-circle"
        class="mr-3"
      >
        Connected
      </v-chip>
      <v-chip
        v-else
        color="error"
        variant="elevated"
        prepend-icon="mdi-close-circle"
        class="mr-3"
      >
        Not Connected
      </v-chip>

      <v-btn
        :icon="theme.global.current.value.dark ? 'mdi-weather-sunny' : 'mdi-weather-night'"
        @click="toggleTheme"
      />
    </v-app-bar>

    <v-main>
      <v-container fluid class="pa-4">
        <!-- Device Connection Card -->
        <v-row>
          <v-col cols="12">
            <DeviceConnection @connection-change="handleConnectionChange" />
          </v-col>
        </v-row>

        <!-- Mode Selector -->
        <v-row v-if="isConnected">
          <v-col cols="12">
            <ModeSelector @mode-change="handleModeChange" />
          </v-col>
        </v-row>

        <!-- Normal Mode - Pre-made Plugins -->
        <v-row v-if="isConnected && currentMode === 'normal'">
          <v-col cols="12">
            <v-card>
              <v-card-title>
                <v-icon icon="mdi-puzzle" class="mr-2" />
                Available Plugins
              </v-card-title>
              <v-card-text>
                <AHT20Sensor :is-connected="isConnected" />
              </v-card-text>
            </v-card>
          </v-col>
        </v-row>

        <!-- Nerd Mode - Raw I2C Operations -->
        <v-row v-if="isConnected && currentMode === 'nerd'">
          <v-col cols="12">
            <NerdMode :is-connected="isConnected" />
          </v-col>
        </v-row>

        <!-- Welcome Message when not connected -->
        <v-row v-if="!isConnected">
          <v-col cols="12">
            <v-card variant="tonal">
              <v-card-text class="text-center pa-8">
                <v-icon icon="mdi-information" size="64" color="primary" class="mb-4" />
                <h2 class="text-h4 mb-4">Welcome to Phone Hub</h2>
                <p class="text-h6 text-medium-emphasis">
                  Connect your Phone Hub device to get started
                </p>
                <p class="mt-4">
                  This hub allows you to communicate with I2C devices through your phone or computer.
                </p>
              </v-card-text>
            </v-card>
          </v-col>
        </v-row>
      </v-container>
    </v-main>
  </v-app>
</template>

<style>
/* Remove default styles */
html, body {
  margin: 0;
  padding: 0;
  overflow-x: hidden;
}
</style>