<script setup lang="ts">
import { useSession } from '../composables/useSession'

const { bootstrap } = useSession()
</script>

<template>
  <header class="app-titlebar" data-tauri-drag-region="deep">
    <div class="titlebar-brand">
      <svg class="titlebar-mark" viewBox="0 0 40 40" aria-hidden="true">
        <rect width="40" height="40" rx="11" fill="currentColor" />
        <path
          d="M20 10v12m0 0 5-5m-5 5-5-5M12 26v3h16v-3"
          fill="none"
          stroke="white"
          stroke-width="2.4"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
      <span class="titlebar-name">Yun115</span>
      <span v-if="bootstrap" class="titlebar-version">v{{ bootstrap.appVersion }}</span>
    </div>
  </header>
</template>
