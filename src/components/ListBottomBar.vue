<script setup lang="ts">
import AppIcon from './AppIcon.vue'

defineProps<{
  selectDisabled: boolean
  summary: string
  showClear?: boolean
  clearDisabled?: boolean
  prevDisabled: boolean
  nextDisabled: boolean
}>()

defineEmits<{
  selectAll: []
  invert: []
  clear: []
  prev: []
  next: []
}>()
</script>

<template>
  <footer class="files-bottom-bar">
    <button
      type="button"
      :disabled="selectDisabled"
      class="files-link-btn"
      @click="$emit('selectAll')"
    >
      全选
    </button>
    <button
      type="button"
      :disabled="selectDisabled"
      class="files-link-btn"
      @click="$emit('invert')"
    >
      反选
    </button>
    <span class="files-count">{{ summary }}</span>
    <button
      v-if="showClear"
      type="button"
      :disabled="clearDisabled"
      class="files-link-btn"
      @click="$emit('clear')"
    >
      清除
    </button>
    <div class="files-bottom-right">
      <button
        type="button"
        :disabled="prevDisabled"
        title="上一页"
        class="page-step"
        @click="$emit('prev')"
      >
        <AppIcon name="chevron-left" />
      </button>
      <button
        type="button"
        :disabled="nextDisabled"
        title="下一页"
        class="page-step"
        @click="$emit('next')"
      >
        <AppIcon name="chevron-right" />
      </button>
      <slot />
    </div>
  </footer>
</template>
