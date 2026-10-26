<script setup lang="ts">
withDefaults(
  defineProps<{
    title: string
    variant?: 'folder' | 'recycle' | 'share' | 'cloud' | 'download' | 'upload'
  }>(),
  { variant: 'folder' }
)
</script>

<template>
  <div class="files-empty">
    <!-- 图标形态对照 115-Desktop 空态：大描边图形 + 标题 + 双行说明，不复制其资源。 -->
    <svg v-if="variant === 'folder'" viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <path
        d="M18 30.5A6.5 6.5 0 0 1 24.5 24H41l6 7h24.5A6.5 6.5 0 0 1 78 37.5v34A6.5 6.5 0 0 1 71.5 78h-47A6.5 6.5 0 0 1 18 71.5v-41Z"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linejoin="round"
      />
      <path
        d="M34 52h28M34 64h18"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linecap="round"
      />
    </svg>
    <svg v-else-if="variant === 'recycle'" viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <path
        d="M34 22h28M28 34h40m-4 0-.8 36.5A7 7 0 0 1 56.3 77H39.7a7 7 0 0 1-6.9-6.5L32 34"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M42 46v18M54 46v18"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linecap="round"
      />
    </svg>
    <svg v-else-if="variant === 'share'" viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <circle cx="68" cy="28" r="10" stroke="currentColor" stroke-width="5.5" />
      <circle cx="28" cy="48" r="10" stroke="currentColor" stroke-width="5.5" />
      <circle cx="68" cy="68" r="10" stroke="currentColor" stroke-width="5.5" />
      <path
        d="M36.5 43.5 59.5 32.5M36.5 52.5 59.5 63.5"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linecap="round"
      />
    </svg>
    <svg v-else-if="variant === 'cloud'" viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <path
        d="M28 70a15 15 0 0 1-1.6-29.9 22 22 0 0 1 42.7-5.6A13.5 13.5 0 0 1 68.5 61"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <circle cx="66" cy="66" r="17" fill="currentColor" />
      <path
        d="M66 57v15m0 0 6.5-6.5M66 72l-6.5-6.5"
        stroke="#fff"
        stroke-width="4.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
    <svg v-else-if="variant === 'download'" viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <path
        d="M48 16v40m0 0 15-15M48 56 33 41"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M24 62v10a8 8 0 0 0 8 8h32a8 8 0 0 0 8-8V62"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
    <svg v-else viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <path
        d="M48 56V16m0 0L33 31M48 16l15 15"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M24 62v10a8 8 0 0 0 8 8h32a8 8 0 0 0 8-8V62"
        stroke="currentColor"
        stroke-width="5.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
    <strong>{{ title }}</strong>
    <p>
      <slot />
    </p>
  </div>
</template>

<style lang="less" scoped>
@import '../../styles/files.less';
</style>
