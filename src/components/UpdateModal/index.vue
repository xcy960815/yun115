<script setup lang="ts">
import { NButton, NModal, NProgress } from 'naive-ui'
import { computed } from 'vue'
import { openExternalUrl, toDesktopError } from '../../api'
import { useUpdaterCheck } from '../../composables/useUpdaterCheck'
import { message } from '../../ui/naive'

const {
  updateInfo,
  updateModalOpen,
  updateInstalling,
  updateStage,
  updateProgress,
  installUpdate,
  setUpdateModalOpen,
  ignoreUpdateVersion
} = useUpdaterCheck()

const modalVisible = computed(() => updateModalOpen.value && updateInfo.value !== null)

const publishedLabel = computed(() => {
  const raw = updateInfo.value?.publishedAt ?? ''
  const timestamp = Date.parse(raw)
  if (Number.isNaN(timestamp)) return ''
  return new Date(timestamp).toLocaleString('zh-CN')
})

const progressHint = computed(() => {
  if (updateStage.value === 'restarting') return '下载完成，正在安装并重启应用…'
  if (updateProgress.value === null) return '正在下载更新包…'
  return `正在下载更新包（${updateProgress.value}%）…`
})

async function openReleasePage() {
  if (!updateInfo.value) return
  try {
    await openExternalUrl(updateInfo.value.releaseUrl)
  } catch (error) {
    message.error(toDesktopError(error).message)
  }
}
</script>

<template>
  <n-modal
    :show="modalVisible"
    preset="card"
    title="发现新版本"
    :bordered="false"
    :closable="!updateInstalling"
    :mask-closable="!updateInstalling"
    :close-on-esc="!updateInstalling"
    style="width: min(460px, calc(100vw - 32px))"
    @update:show="setUpdateModalOpen"
  >
    <div v-if="updateInfo" class="update-modal-body">
      <p class="update-modal-version">
        v{{ updateInfo.currentVersion }} → v{{ updateInfo.latestVersion }}
        <span v-if="publishedLabel"> · {{ publishedLabel }}</span>
      </p>

      <div class="update-modal-notes">
        {{ updateInfo.notes.trim() || '暂无更新说明。' }}
      </div>

      <div v-if="updateInstalling" class="update-modal-progress">
        <p class="update-modal-progress-label">{{ progressHint }}</p>
        <n-progress
          type="line"
          :percentage="updateProgress ?? 100"
          :processing="updateProgress === null || updateStage === 'restarting'"
          :show-indicator="false"
          :height="6"
        />
      </div>

      <div class="update-modal-actions">
        <n-button
          type="primary"
          size="small"
          :loading="updateInstalling"
          :disabled="updateInstalling"
          @click="installUpdate"
        >
          立即更新并重启
        </n-button>
        <n-button secondary size="small" :disabled="updateInstalling" @click="openReleasePage">
          查看发布页
        </n-button>
        <n-button
          quaternary
          size="small"
          :disabled="updateInstalling"
          @click="ignoreUpdateVersion(updateInfo.latestVersion)"
        >
          忽略此版本
        </n-button>
        <n-button
          quaternary
          size="small"
          :disabled="updateInstalling"
          @click="setUpdateModalOpen(false)"
        >
          稍后提醒
        </n-button>
      </div>
    </div>
  </n-modal>
</template>

<style lang="less" scoped>
.update-modal-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.update-modal-version {
  margin: 0;
  font-size: 13px;
  color: var(--muted);
}

.update-modal-notes {
  max-height: 220px;
  overflow-y: auto;
  padding: 10px 12px;
  border-radius: 8px;
  border: 1px solid var(--modal-border);
  background: var(--modal-inset);
  color: var(--text);
  font-size: 12px;
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-word;
}

.update-modal-progress {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.update-modal-progress-label {
  margin: 0;
  font-size: 12px;
  color: var(--muted);
}

.update-modal-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
