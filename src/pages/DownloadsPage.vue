<script setup lang="ts">
import { onMounted } from 'vue'
import PreviewBanner from '../components/PreviewBanner.vue'
import { useDownloads } from '../composables/useDownloads'
import { useSession } from '../composables/useSession'
import { formatBytes } from '../utils/format'

const { previewMode, authenticated } = useSession()

const {
  downloads,
  downloadError,
  syncDownloadSnapshot,
  cancelDownloadFlow,
  pauseDownloadFlow,
  resumeDownloadFlow,
  retryDownloadFlow,
  openDownloadedFile,
  revealDownloadedFile,
  downloadStatusText,
  downloadPercent
} = useDownloads()

onMounted(() => {
  void syncDownloadSnapshot()
})
</script>

<template>
  <main class="browser-view">
    <PreviewBanner />

    <section class="browser-header">
      <div>
        <p class="eyebrow">传输</p>
        <h2>传输任务</h2>
      </div>
      <div class="browser-actions">
        <button type="button" class="button button--ghost button--small" @click="syncDownloadSnapshot">
          刷新
        </button>
      </div>
    </section>

    <section class="panel download-panel" aria-label="下载任务">
      <p v-if="downloadError" class="error-banner">{{ downloadError.message }}</p>

      <div v-if="!downloads.length" class="download-empty muted">
        <template v-if="previewMode && !authenticated">
          界面预览 · 传输：此处为上传/下载任务列表空态示意。真实传输需填写 app_id 并登录后，从主页发起。
        </template>
        <template v-else>
          暂无传输任务。单个下载、批量下载与文件夹递归下载都会显示在这里。
        </template>
      </div>
      <ul v-else class="download-list">
        <li v-for="task in downloads" :key="task.id" class="download-item">
          <div class="download-summary">
            <span class="download-name" :title="task.destination">{{ task.fileName }}</span>
            <span class="download-status" :class="{ [`status--${task.status}`]: true }">
              {{ downloadStatusText(task) }}
            </span>
          </div>
          <div
            v-if="task.bytesTotal > 0 && task.status !== 'completed'"
            class="progress-track"
            aria-hidden="true"
          >
            <div class="progress-fill" :style="{ width: `${downloadPercent(task)}%` }"></div>
          </div>
          <p v-if="task.bytesTotal > 0" class="download-meta muted">
            {{ formatBytes(task.bytesDone) }} / {{ formatBytes(task.bytesTotal) }}
          </p>
          <p v-else-if="task.status === 'paused'" class="download-meta muted">
            已暂停，已下载分片会保留。
          </p>
          <p v-else class="download-meta muted">等待任务开始…</p>
          <p v-if="task.status === 'failed' && task.error" class="download-error">
            {{ task.error.message }}
          </p>
          <div class="download-actions">
            <button
              v-if="task.status === 'queued' || task.status === 'downloading'"
              type="button"
              class="button button--ghost button--small"
              @click="pauseDownloadFlow(task)"
            >
              暂停
            </button>
            <button
              v-if="task.status === 'paused'"
              type="button"
              class="button button--ghost button--small"
              @click="resumeDownloadFlow(task)"
            >
              继续
            </button>
            <button
              v-if="
                task.status === 'queued' ||
                task.status === 'downloading' ||
                task.status === 'paused'
              "
              type="button"
              class="button button--ghost button--small"
              @click="cancelDownloadFlow(task)"
            >
              取消
            </button>
            <button
              v-if="task.status === 'cancelled' || task.status === 'failed'"
              type="button"
              class="button button--ghost button--small"
              @click="retryDownloadFlow(task)"
            >
              重试
            </button>
            <template v-if="task.status === 'completed'">
              <button
                type="button"
                class="button button--ghost button--small"
                @click="openDownloadedFile(task)"
              >
                打开文件
              </button>
              <button
                type="button"
                class="button button--ghost button--small"
                @click="revealDownloadedFile(task)"
              >
                所在文件夹
              </button>
            </template>
          </div>
        </li>
      </ul>
    </section>
  </main>
</template>
