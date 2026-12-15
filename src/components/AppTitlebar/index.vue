<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import AppIcon from '../AppIcon.vue'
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
      <AppIcon name="brand-mark" class="titlebar-mark" />
      <span class="titlebar-name">Yun115</span>
      <span v-if="bootstrap" class="titlebar-version">v{{ bootstrap.appVersion }}</span>
    </div>

    <div v-if="isSettings" data-tauri-drag-region="false" class="titlebar-search">
      <AppIcon name="search-bold" class="titlebar-search-icon" />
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
        <AppIcon name="close-sm" />
      </button>
    </div>
  </header>
</template>

<style lang="less" scoped>
@import './AppTitlebar.less';
</style>
