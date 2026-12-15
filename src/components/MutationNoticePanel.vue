<script setup lang="ts">
import { NButton } from 'naive-ui'
import type { MutationNotice } from '../composables/useMutationNotice'

defineProps<{
  notice: MutationNotice
  hideEmptySummary?: boolean
}>()

defineEmits<{ close: [] }>()
</script>

<template>
  <section aria-label="写操作结果" :class="['panel', 'batch-panel']">
    <header class="download-head">
      <p class="eyebrow">{{ notice.title }}结果</p>
      <n-button text type="primary" @click="$emit('close')">关闭</n-button>
    </header>
    <p
      v-if="
        !(
          hideEmptySummary &&
          notice.succeeded === 0 &&
          notice.failures.length === 0 &&
          notice.unverified === 0 &&
          notice.note
        )
      "
      :class="['muted', 'batch-summary']"
    >
      成功 {{ notice.succeeded }} 项<template v-if="notice.failures.length"
        >，失败 {{ notice.failures.length }} 项</template
      ><template v-if="notice.unverified">，待核对 {{ notice.unverified }} 项</template>。
    </p>
    <p v-if="notice.note" class="hint">{{ notice.note }}</p>
    <ul v-if="notice.failures.length" class="batch-failure-list">
      <li v-for="(failure, index) in notice.failures" :key="`${failure.name}-${index}`">
        <span class="batch-failure-name">{{ failure.name }}</span>
        <span class="muted">{{ failure.message }}</span>
      </li>
    </ul>
  </section>
</template>
