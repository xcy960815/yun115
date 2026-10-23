<script setup lang="ts">
import { computed } from 'vue'
import PreviewBanner from '../components/PreviewBanner.vue'
import { useSession } from '../composables/useSession'

const { previewMode, authenticated, configured, liveAccessError } = useSession()

const gate = computed(() => liveAccessError())
</script>

<template>
  <main class="browser-view">
    <PreviewBanner />

    <section class="browser-header">
      <div>
        <p class="eyebrow">云下载</p>
        <h2>离线 / 云下载</h2>
      </div>
    </section>

    <section class="panel file-panel">
      <div class="empty-state">
        <strong>{{ previewMode && !authenticated ? '界面预览 · 云下载' : '暂无云下载任务' }}</strong>
        <span v-if="previewMode && !authenticated">
          示例空态：此处将展示离线下载 / 云下载任务列表。需填写 app_id 并登录后使用；当前不会调用 115
          接口。
        </span>
        <span v-else-if="gate">{{ gate.message }}</span>
        <span v-else>添加链接后，云下载任务会出现在这里。</span>
      </div>
    </section>

    <p v-if="!configured" class="hint">可在左侧「设置」中填写 app_id。</p>
  </main>
</template>
