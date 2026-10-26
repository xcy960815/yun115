<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { useSession } from '../../composables/useSession'
import { useSettingsSearch } from '../../composables/useSettingsSearch'
const route = useRoute()
const { bootstrap } = useSession()
const { settingsSearchQuery, clearSettingsSearch } = useSettingsSearch()
const searchInput = ref<HTMLInputElement | null>(null)
const isSettings = computed(() => route.name === 'settings')

watch(
  () => route.name,
  (name) => {
    if (name !== 'settings') clearSettingsSearch()
  },
  { immediate: true }
)

function clearSearch() {
  clearSettingsSearch()
  searchInput.value?.focus()
}
</script>

<template>
  <header data-tauri-drag-region="deep" class="app-titlebar">
    <div class="titlebar-brand">
      <svg viewBox="0 0 40 40" aria-hidden="true" class="titlebar-mark">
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

    <div v-if="isSettings" data-tauri-drag-region="false" class="titlebar-search">
      <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" class="titlebar-search-icon">
        <circle cx="10.5" cy="10.5" r="5.5" stroke="currentColor" stroke-width="1.8" />
        <path d="m15 15 4 4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
      </svg>
      <input
        ref="searchInput"
        v-model="settingsSearchQuery"
        type="search"
        placeholder="搜索设置…"
        aria-label="搜索设置"
        autocomplete="off"
        spellcheck="false"
        @keydown.esc.prevent="clearSearch"
        class="titlebar-search-input"
      />
      <button
        v-if="settingsSearchQuery"
        type="button"
        aria-label="清除搜索"
        @click="clearSearch"
        class="titlebar-search-clear"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="m7 7 10 10M17 7 7 17"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
          />
        </svg>
      </button>
    </div>
  </header>
</template>

<style lang="less" scoped>
@import './AppTitlebar.less';
</style>
