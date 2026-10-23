<script setup lang="ts">
import { computed, onMounted } from 'vue'
import PreviewBanner from '../components/PreviewBanner.vue'
import { useDownloads } from '../composables/useDownloads'
import { useSession } from '../composables/useSession'
import { useUploads } from '../composables/useUploads'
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

const {
  uploads,
  uploadError,
  syncUploadSnapshot,
  cancelUploadFlow,
  retryUploadFlow,
  uploadStatusText,
  uploadPercent
} = useUploads()

const hasAnyTask = computed(() => downloads.value.length > 0 || uploads.value.length > 0)

onMounted(() => {
  void syncDownloadSnapshot()
  void syncUploadSnapshot()
})

function refreshAll() {
  void syncDownloadSnapshot()
  void syncUploadSnapshot()
}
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
        <button type="button" class="button button--ghost button--small" @click="refreshAll">
          刷新
        </button>
      </div>
    </section>

    <section class="panel download-panel" aria-label="上传任务">
      <header class="download-head">
        <p class="eyebrow">上传</p>
      </header>
      <p v-if="uploadError" class="error-banner">{{ uploadError.message }}</p>
      <div v-if="!uploads.length" class="download-empty muted">
        暂无上传任务。可在主页当前目录点击「上传文件」加入队列（不支持整夹上传）。
      </div>
      <ul v-else class="download-list">
        <li v-for="task in uploads" :key="task.id" class="download-item">
          <div class="download-summary">
            <span class="download-name" :title="task.localPath">{{ task.fileName }}</span>
            <span class="download-status" :class="{ [`status--${task.status}`]: true }">
              {{ uploadStatusText(task) }}
            </span>
          </div>
          <div
            v-if="task.bytesTotal > 0 && task.status !== 'completed'"
            class="progress-track"
            aria-hidden="true"
          >
            <div class="progress-fill" :style="{ width: `${uploadPercent(task)}%` }"></div>
          </div>
          <p v-if="task.bytesTotal > 0" class="download-meta muted">
            {{ formatBytes(task.bytesDone) }} / {{ formatBytes(task.bytesTotal) }}
            <template v-if="task.instant"> · 秒传</template>
          </p>
          <p v-else class="download-meta muted">等待任务开始…</p>
          <p v-if="task.status === 'failed' && task.error" class="download-error">
            {{ task.error.message }}
          </p>
          <div class="download-actions">
            <button
              v-if="
                task.status === 'queued' ||
                task.status === 'hashing' ||
                task.status === 'uploading'
              "
              type="button"
              class="button button--ghost button--small"
              @click="cancelUploadFlow(task)"
            >
              取消
            </button>
            <button
              v-if="task.status === 'cancelled' || task.status === 'failed'"
              type="button"
              class="button button--ghost button--small"
              @click="retryUploadFlow(task)"
            >
              重试
            </button>
          </div>
        </li>
      </ul>
    </section>

    <section class="panel download-panel" aria-label="下载任务">
      <header class="download-head">
        <p class="eyebrow">下载</p>
      </header>
      <p v-if="downloadError" class="error-banner">{{ downloadError.message }}</p>

      <div v-if="!downloads.length" class="download-empty muted">
        <template v-if="previewMode && !authenticated && !hasAnyTask">
          界面预览 · 传输：此处为上传/下载任务列表空态示意。真实传输需填写 app_id 并登录后，从主页发起。
        </template>
        <template v-else>
          暂无下载任务。单个下载、批量下载与文件夹递归下载都会显示在这里。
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
