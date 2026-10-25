<script setup lang="ts">
import {
  NButton,
  NCheckbox,
  NDropdown,
  NProgress,
  type DropdownDividerOption,
  type DropdownOption
} from 'naive-ui'
import { computed, onMounted, ref } from 'vue'
import type { DownloadTaskView, UploadTaskView } from '../api/desktop'
import { useDownloads } from '../composables/useDownloads'
import { useSession } from '../composables/useSession'
import { useUploads } from '../composables/useUploads'
import { formatBytes } from '../utils/format'

type TransferTab = 'downloads' | 'uploads'

const { authenticated } = useSession()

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

const activeTab = ref<TransferTab>('downloads')
const selectedDownloads = ref<Set<string>>(new Set())
const selectedUploads = ref<Set<string>>(new Set())

const ctxMenuShow = ref(false)
const ctxMenuX = ref(0)
const ctxMenuY = ref(0)
const ctxTarget = ref<DownloadTaskView | UploadTaskView | null>(null)

const currentTasks = computed<Array<DownloadTaskView | UploadTaskView>>(() =>
  activeTab.value === 'downloads' ? downloads.value : uploads.value
)
const currentSelectedIds = computed(() =>
  activeTab.value === 'downloads' ? selectedDownloads.value : selectedUploads.value
)
const selectedTasks = computed(() =>
  currentTasks.value.filter((task) => currentSelectedIds.value.has(task.id))
)
const selectedBytes = computed(() =>
  selectedTasks.value.reduce((total, task) => total + task.bytesTotal, 0)
)
const unfinishedCount = computed(
  () =>
    currentTasks.value.filter((task) => task.status !== 'completed' && task.status !== 'cancelled')
      .length
)
const currentError = computed(() =>
  activeTab.value === 'downloads' ? downloadError.value : uploadError.value
)

onMounted(() => {
  void syncDownloadSnapshot()
  void syncUploadSnapshot()
})

function refreshAll() {
  void syncDownloadSnapshot()
  void syncUploadSnapshot()
}

function switchTab(tab: TransferTab) {
  activeTab.value = tab
}

function updateSelection(next: Set<string>) {
  if (activeTab.value === 'downloads') selectedDownloads.value = next
  else selectedUploads.value = next
}

function rowChecked(id: string) {
  return currentSelectedIds.value.has(id)
}

function toggleSelected(id: string) {
  const next = new Set(currentSelectedIds.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  updateSelection(next)
}

function selectAllPage() {
  updateSelection(new Set(currentTasks.value.map((task) => task.id)))
}

function invertSelection() {
  const next = new Set<string>()
  for (const task of currentTasks.value) {
    if (!currentSelectedIds.value.has(task.id)) next.add(task.id)
  }
  updateSelection(next)
}

function clearSelection() {
  updateSelection(new Set())
}

function openCtxMenu(event: MouseEvent) {
  ctxMenuX.value = event.clientX
  ctxMenuY.value = event.clientY
  ctxMenuShow.value = true
}

function onRowContextMenu(event: MouseEvent, task: DownloadTaskView | UploadTaskView) {
  event.preventDefault()
  event.stopPropagation()
  if (!currentSelectedIds.value.has(task.id)) {
    updateSelection(new Set([task.id]))
  }
  ctxTarget.value = task
  openCtxMenu(event)
}

function onEmptyContextMenu(event: MouseEvent) {
  event.preventDefault()
  ctxTarget.value = null
  openCtxMenu(event)
}

function isDownloadTask(task: DownloadTaskView | UploadTaskView): task is DownloadTaskView {
  return 'destination' in task
}

const ctxMenuOptions = computed((): Array<DropdownOption | DropdownDividerOption> => {
  if (!ctxTarget.value) {
    return [{ label: '刷新', key: 'refresh' }]
  }

  const task = ctxTarget.value
  const options: Array<DropdownOption | DropdownDividerOption> = []

  if (activeTab.value === 'downloads' && isDownloadTask(task)) {
    if (task.status === 'queued' || task.status === 'downloading') {
      options.push({ label: '暂停', key: 'pause' })
    }
    if (task.status === 'paused') {
      options.push({ label: '继续', key: 'resume' })
    }
    if (task.status === 'queued' || task.status === 'downloading' || task.status === 'paused') {
      options.push({ label: '取消', key: 'cancel' })
    }
    if (task.status === 'cancelled' || task.status === 'failed') {
      options.push({ label: '重试', key: 'retry' })
    }
    if (task.status === 'completed') {
      options.push({ label: '打开文件', key: 'open' })
      options.push({ label: '所在文件夹', key: 'reveal' })
    }
  } else if (!isDownloadTask(task)) {
    if (task.status === 'queued' || task.status === 'hashing' || task.status === 'uploading') {
      options.push({ label: '取消', key: 'cancel' })
    }
    if (task.status === 'cancelled' || task.status === 'failed') {
      options.push({ label: '重试', key: 'retry' })
    }
  }

  if (options.length > 0) {
    options.push({ type: 'divider', key: 'd-refresh' })
  }
  options.push({ label: '刷新', key: 'refresh' })
  return options
})

function onCtxMenuShowUpdate(show: boolean) {
  ctxMenuShow.value = show
}

function onCtxMenuSelect(key: string | number) {
  ctxMenuShow.value = false
  const action = String(key)
  const task = ctxTarget.value

  switch (action) {
    case 'refresh':
      refreshAll()
      break
    case 'pause':
      if (task && isDownloadTask(task)) void pauseDownloadFlow(task)
      break
    case 'resume':
      if (task && isDownloadTask(task)) void resumeDownloadFlow(task)
      break
    case 'cancel':
      if (!task) break
      if (isDownloadTask(task)) void cancelDownloadFlow(task)
      else void cancelUploadFlow(task)
      break
    case 'retry':
      if (!task) break
      if (isDownloadTask(task)) void retryDownloadFlow(task)
      else void retryUploadFlow(task)
      break
    case 'open':
      if (task && isDownloadTask(task)) void openDownloadedFile(task)
      break
    case 'reveal':
      if (task && isDownloadTask(task)) void revealDownloadedFile(task)
      break
    default:
      break
  }
}
</script>

<template>
  <main class="files-page">
    <header class="transfer-tabs" role="tablist" aria-label="传输管理">
      <button
        type="button"
        role="tab"
        class="transfer-tab"
        :class="{ 'is-active': activeTab === 'downloads' }"
        :aria-selected="activeTab === 'downloads'"
        @click="switchTab('downloads')"
      >
        下载管理
      </button>
      <button
        type="button"
        role="tab"
        class="transfer-tab"
        :class="{ 'is-active': activeTab === 'uploads' }"
        :aria-selected="activeTab === 'uploads'"
        @click="switchTab('uploads')"
      >
        上传管理
      </button>
    </header>

    <section class="files-actions files-actions--plain transfer-actions" aria-label="传输操作">
      <button type="button" class="files-action" title="刷新下载与上传任务" @click="refreshAll">
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M19 12a7 7 0 1 1-2.05-4.95M19 4v3.5h-3.5"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        刷新
      </button>
    </section>

    <p v-if="currentError" class="error-banner">{{ currentError.message }}</p>

    <template v-if="activeTab === 'downloads'">
      <section
        v-if="downloads.length"
        class="files-table-wrap transfer-table-panel"
        aria-label="下载任务"
      >
        <div class="files-table-scroll" @contextmenu="onEmptyContextMenu">
          <table class="files-table transfer-table">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th class="files-cell-center" style="width: 84px">大小</th>
                <th class="files-cell-center" style="width: 190px">进度</th>
                <th class="files-cell-center" style="width: 84px">状态</th>
                <th style="width: 190px"></th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="task in downloads"
                :key="task.id"
                :class="{ 'is-selected': rowChecked(task.id) }"
                @contextmenu="onRowContextMenu($event, task)"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(task.id)"
                    @update:checked="() => toggleSelected(task.id)"
                  />
                </td>
                <td>
                  <span class="files-name-cell">
                    <svg class="files-file-icon" viewBox="0 0 24 24" fill="none" aria-hidden="true">
                      <path
                        d="M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linejoin="round"
                      />
                      <path d="M13.5 3.5V8H18" stroke="currentColor" stroke-width="1.6" />
                    </svg>
                    <span class="files-name-stack">
                      <span class="item-name" :title="task.fileName">{{ task.fileName }}</span>
                      <span
                        v-if="task.status === 'failed' && task.error"
                        class="transfer-task-error"
                        :title="task.error.message"
                        >{{ task.error.message }}</span
                      >
                      <span v-else class="files-name-url" :title="task.destination">{{
                        task.destination
                      }}</span>
                    </span>
                  </span>
                </td>
                <td class="files-cell-center files-cell-num">
                  {{ task.bytesTotal > 0 ? formatBytes(task.bytesTotal) : '—' }}
                </td>
                <td class="transfer-progress-cell">
                  <template v-if="task.bytesTotal > 0">
                    <n-progress
                      type="line"
                      :percentage="downloadPercent(task)"
                      :show-indicator="false"
                    />
                    <span class="transfer-progress-meta">
                      {{ downloadPercent(task) }}% · {{ formatBytes(task.bytesDone) }} /
                      {{ formatBytes(task.bytesTotal) }}
                    </span>
                  </template>
                  <span v-else-if="task.status === 'paused'" class="transfer-progress-meta">
                    已暂停，已下载分片会保留
                  </span>
                  <span v-else class="transfer-progress-meta">等待任务开始…</span>
                </td>
                <td class="files-cell-center">
                  <span class="download-status" :class="`status--${task.status}`">{{
                    downloadStatusText(task)
                  }}</span>
                </td>
                <td>
                  <div class="transfer-task-actions">
                    <n-button
                      v-if="task.status === 'queued' || task.status === 'downloading'"
                      secondary
                      size="small"
                      @click="pauseDownloadFlow(task)"
                    >
                      暂停
                    </n-button>
                    <n-button
                      v-if="task.status === 'paused'"
                      secondary
                      size="small"
                      @click="resumeDownloadFlow(task)"
                    >
                      继续
                    </n-button>
                    <n-button
                      v-if="
                        task.status === 'queued' ||
                        task.status === 'downloading' ||
                        task.status === 'paused'
                      "
                      secondary
                      size="small"
                      @click="cancelDownloadFlow(task)"
                    >
                      取消
                    </n-button>
                    <n-button
                      v-if="task.status === 'cancelled' || task.status === 'failed'"
                      secondary
                      size="small"
                      @click="retryDownloadFlow(task)"
                    >
                      重试
                    </n-button>
                    <template v-if="task.status === 'completed'">
                      <n-button secondary size="small" @click="openDownloadedFile(task)">
                        打开文件
                      </n-button>
                      <n-button secondary size="small" @click="revealDownloadedFile(task)">
                        所在文件夹
                      </n-button>
                    </template>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <div v-else class="files-empty transfer-empty" @contextmenu="onEmptyContextMenu">
        <svg viewBox="0 0 96 96" fill="none" aria-hidden="true">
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
        <strong>暂无下载任务</strong>
        <p>
          <template v-if="!authenticated">登录后可以从文件列表中选择文件进行下载</template>
          <template v-else> 还没有添加任何下载任务<br />可以从文件列表中选择文件进行下载 </template>
        </p>
      </div>
    </template>

    <template v-else>
      <section
        v-if="uploads.length"
        class="files-table-wrap transfer-table-panel"
        aria-label="上传任务"
      >
        <div class="files-table-scroll" @contextmenu="onEmptyContextMenu">
          <table class="files-table transfer-table">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th class="files-cell-center" style="width: 84px">大小</th>
                <th class="files-cell-center" style="width: 190px">进度</th>
                <th class="files-cell-center" style="width: 84px">状态</th>
                <th style="width: 190px"></th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="task in uploads"
                :key="task.id"
                :class="{ 'is-selected': rowChecked(task.id) }"
                @contextmenu="onRowContextMenu($event, task)"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(task.id)"
                    @update:checked="() => toggleSelected(task.id)"
                  />
                </td>
                <td>
                  <span class="files-name-cell">
                    <svg class="files-file-icon" viewBox="0 0 24 24" fill="none" aria-hidden="true">
                      <path
                        d="M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linejoin="round"
                      />
                      <path d="M13.5 3.5V8H18" stroke="currentColor" stroke-width="1.6" />
                    </svg>
                    <span class="files-name-stack">
                      <span class="item-name" :title="task.localPath">{{
                        task.relativePath || task.fileName
                      }}</span>
                      <span
                        v-if="task.status === 'failed' && task.error"
                        class="transfer-task-error"
                        :title="task.error.message"
                        >{{ task.error.message }}</span
                      >
                      <span v-else class="files-name-url" :title="task.localPath">{{
                        task.localPath
                      }}</span>
                    </span>
                  </span>
                </td>
                <td class="files-cell-center files-cell-num">
                  {{ task.bytesTotal > 0 ? formatBytes(task.bytesTotal) : '—' }}
                </td>
                <td class="transfer-progress-cell">
                  <template v-if="task.bytesTotal > 0">
                    <n-progress
                      type="line"
                      :percentage="uploadPercent(task)"
                      :show-indicator="false"
                    />
                    <span class="transfer-progress-meta">
                      {{ uploadPercent(task) }}% · {{ formatBytes(task.bytesDone) }} /
                      {{ formatBytes(task.bytesTotal) }}
                      <template v-if="task.instant"> · 秒传</template>
                    </span>
                  </template>
                  <span v-else-if="task.status === 'hashing'" class="transfer-progress-meta">
                    正在准备…
                  </span>
                  <span v-else class="transfer-progress-meta">等待任务开始…</span>
                </td>
                <td class="files-cell-center">
                  <span class="download-status" :class="`status--${task.status}`">{{
                    uploadStatusText(task)
                  }}</span>
                </td>
                <td>
                  <div class="transfer-task-actions">
                    <n-button
                      v-if="
                        task.status === 'queued' ||
                        task.status === 'hashing' ||
                        task.status === 'uploading'
                      "
                      secondary
                      size="small"
                      @click="cancelUploadFlow(task)"
                    >
                      取消
                    </n-button>
                    <n-button
                      v-if="task.status === 'cancelled' || task.status === 'failed'"
                      secondary
                      size="small"
                      @click="retryUploadFlow(task)"
                    >
                      重试
                    </n-button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <div v-else class="files-empty transfer-empty" @contextmenu="onEmptyContextMenu">
        <svg viewBox="0 0 96 96" fill="none" aria-hidden="true">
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
        <strong>暂无上传任务</strong>
        <p>
          <template v-if="!authenticated">登录后可以在主页当前目录上传文件</template>
          <template v-else>
            还没有添加上传任务<br />可以在主页当前目录点击「上传文件」加入队列
          </template>
        </p>
      </div>
    </template>

    <footer class="files-bottom-bar">
      <button
        type="button"
        class="files-link-btn"
        :disabled="currentTasks.length === 0"
        @click="selectAllPage"
      >
        全选
      </button>
      <button
        type="button"
        class="files-link-btn"
        :disabled="currentTasks.length === 0"
        @click="invertSelection"
      >
        反选
      </button>
      <span class="files-count">共 {{ currentTasks.length }} 个</span>
      <span v-if="selectedTasks.length" class="files-count files-count--selected">
        已选 {{ selectedTasks.length }} 项<template v-if="selectedBytes > 0"
          >，共 {{ formatBytes(selectedBytes) }}</template
        >
      </span>
      <button
        v-if="selectedTasks.length"
        type="button"
        class="files-link-btn"
        @click="clearSelection"
      >
        清除
      </button>
      <div class="files-bottom-right">
        <span class="files-count">未完成: {{ unfinishedCount }} 个</span>
      </div>
    </footer>

    <n-dropdown
      placement="bottom-start"
      trigger="manual"
      :x="ctxMenuX"
      :y="ctxMenuY"
      :show="ctxMenuShow"
      :options="ctxMenuOptions"
      @select="onCtxMenuSelect"
      @update:show="onCtxMenuShowUpdate"
    />
  </main>
</template>
