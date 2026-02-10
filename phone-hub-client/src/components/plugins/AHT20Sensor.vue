<template>
  <v-card>
    <v-card-title class="d-flex align-center">
      <v-icon icon="mdi-thermometer" color="primary" class="mr-2" size="large" />
      AHT20 Temperature & Humidity Sensor
    </v-card-title>

    <v-card-text>
      <v-alert v-if="!isConnected" type="info" variant="tonal" class="mb-4">
        Please connect to the device first
      </v-alert>

      <v-row v-if="data" class="mb-4">
        <v-col cols="12" md="6">
          <v-card variant="tonal" color="orange-lighten-4">
            <v-card-text class="text-center">
              <v-icon icon="mdi-thermometer" color="orange-darken-2" size="48" />
              <div class="text-h4 font-weight-bold mt-2">
                {{ data.temperature.toFixed(2) }}°C
              </div>
              <div class="text-subtitle-1 text-medium-emphasis">
                {{ ((data.temperature * 9/5) + 32).toFixed(2) }}°F
              </div>
              <div class="text-caption mt-1">Temperature</div>
            </v-card-text>
          </v-card>
        </v-col>

        <v-col cols="12" md="6">
          <v-card variant="tonal" color="blue-lighten-4">
            <v-card-text class="text-center">
              <v-icon icon="mdi-water" color="blue-darken-2" size="48" />
              <div class="text-h4 font-weight-bold mt-2">
                {{ data.humidity.toFixed(2) }}%
              </div>
              <div class="text-subtitle-1 text-medium-emphasis">
                Relative Humidity
              </div>
              <div class="text-caption mt-1">Humidity</div>
            </v-card-text>
          </v-card>
        </v-col>
      </v-row>

      <v-progress-linear
        v-if="data"
        :model-value="data.humidity"
        color="blue"
        height="20"
        class="mb-4"
      >
        <template #default>
          <strong>{{ Math.ceil(data.humidity) }}%</strong>
        </template>
      </v-progress-linear>

      <v-btn
        color="primary"
        block
        size="large"
        :disabled="!isConnected"
        :loading="isReading"
        @click="readSensor"
      >
        <v-icon icon="mdi-refresh" class="mr-2" />
        Read Sensor
      </v-btn>

      <v-alert
        v-if="error"
        type="error"
        class="mt-4"
        closable
        @click:close="error = ''"
      >
        {{ error }}
      </v-alert>

      <v-alert
        v-if="lastUpdate"
        type="success"
        class="mt-4"
        variant="tonal"
      >
        Last updated: {{ lastUpdate.toLocaleTimeString() }}
      </v-alert>
    </v-card-text>
  </v-card>
</template>

<script setup lang="ts">
import { ref } from 'vue';
import { readAht20 } from '../../api/tauri';
import type { AHT20Data } from '../../types';

const props = defineProps<{
  isConnected: boolean;
}>();

const data = ref<AHT20Data | null>(null);
const isReading = ref(false);
const error = ref('');
const lastUpdate = ref<Date | null>(null);

async function readSensor() {
  if (!props.isConnected) {
    error.value = 'Not connected to device';
    return;
  }

  isReading.value = true;
  error.value = '';

  try {
    data.value = await readAht20();
    lastUpdate.value = new Date();
  } catch (e) {
    error.value = `Failed to read sensor: ${e}`;
    console.error('AHT20 read error:', e);
  } finally {
    isReading.value = false;
  }
}
</script>
