<template>
  <v-card>
    <v-tabs
      v-model="selectedMode"
      bg-color="primary"
      grow
      @update:model-value="handleModeChange"
    >
      <v-tab value="normal">
        <v-icon icon="mdi-view-dashboard" class="mr-2" />
        Normal Mode
      </v-tab>
      <v-tab value="nerd">
        <v-icon icon="mdi-console" class="mr-2" />
        Nerd Mode
      </v-tab>
    </v-tabs>
  </v-card>
</template>

<script setup lang="ts">
import { ref } from 'vue';

const emit = defineEmits<{
  modeChange: [mode: 'normal' | 'nerd'];
}>();

const selectedMode = ref<'normal' | 'nerd'>('normal');

function handleModeChange(mode: 'normal' | 'nerd') {
  emit('modeChange', mode);
}
</script>
