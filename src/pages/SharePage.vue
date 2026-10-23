<script setup lang="ts">
import { NEmpty } from 'naive-ui'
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
        <p class="eyebrow">分享</p>
        <h2>我的分享</h2>
      </div>
    </section>

    <section class="panel file-panel">
      <n-empty class="panel-empty">
        <template #default>
          <strong>{{ previewMode && !authenticated ? '界面预览 · 分享' : '不支持分享' }}</strong>
          <p class="muted empty-desc">
            <template v-if="previewMode && !authenticated">
              官方 Open API 不支持分享，故本客户端不实现。预览仅示意页面布局，不会调用 115 接口。
            </template>
            <template v-else-if="gate">{{ gate.message }}</template>
            <template v-else>官方 Open API 不支持分享，故本客户端不实现。</template>
          </p>
        </template>
      </n-empty>
    </section>

    <p v-if="!configured" class="hint">可在左侧「设置」中填写 app_id。</p>
  </main>
</template>
