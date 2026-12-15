<script setup lang="ts">
import {
  type DropdownDividerOption,
  type DropdownOption,
  NButton,
  NCheckbox,
  NDropdown,
  NProgress
} from 'naive-ui'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import type { DownloadTaskView, UploadTaskView } from '../../api'
import AppIcon from '../../components/AppIcon.vue'
import ListEmptyState from '../../components/ListEmptyState/index.vue'
import { useConfirm } from '../../composables/useConfirm'
import { useContextMenu } from '../../composables/useContextMenu'
import { useDownloads } from '../../composables/useDownloads'
import { useRowSelection } from '../../composables/useRowSelection'
import { useSession } from '../../composables/useSession'
import { useUploads } from '../../composables/useUploads'
import { formatBytes } from '../../utils/format'
import { createListKeydownHandler } from '../../utils/keyboard'

type TransferTab = 'downloads' | 'uploads'
type TransferTask = DownloadTaskView | UploadTaskView

const { authenticated } = useSession()
const { askConfirm } = useConfirm()
const dl = useDownloads()
const ul = useUploads()

const activeTab = ref<TransferTab>('downloads')
const downloadSelection = useRowSelection(dl.downloads, (task) => task.id)
const uploadSelection = useRowSelection(ul.uploads, (task) => task.id)

const {
  ctxMenuShow,
  ctxMenuX,
  ctxMenuY,
  ctxTarget,
  closeCtxMenu,
  onCtxMenuShowUpdate,
  onEmptyContextMenu,
  onRowContextMenu: openRowCtxMenu
} = useContextMenu<TransferTask>()

function isDownloadTask(task: TransferTask): task is DownloadTaskView {
  return 'destination' in task
}

function isPausable(task: TransferTask): boolean {
  return (
    task.status === 'queued' ||
    task.status === 'downloading' ||
    task.status === 'hashing' ||
    task.status === 'uploading'
  )
}

function isStartable(task: TransferTask): boolean {
  return task.status === 'paused' || task.status === 'failed' || task.status === 'cancelled'
}

function isCancelable(task: TransferTask): boolean {
  return task.status !== 'completed' && task.status !== 'cancelled' && task.status !== 'failed'
}

const activeSelection = computed(() =>
  activeTab.value === 'downloads' ? downloadSelection : uploadSelection
)
const currentTasks = computed<TransferTask[]>(() =>
  activeTab.value === 'downloads' ? dl.downloads.value : ul.uploads.value
)
const selectedTasks = computed(() => activeSelection.value.selectedItems.value)
const selectedBytes = computed(() =>
  selectedTasks.value.reduce((total, task) => total + task.bytesTotal, 0)
)
const unfinishedCount = computed(
  () =>
    currentTasks.value.filter((t) => t.status !== 'completed' && t.status !== 'cancelled').length
)
const currentError = computed(() =>
  activeTab.value === 'downloads' ? dl.downloadError.value : ul.uploadError.value
)
const totalSpeedBps = computed(() => {
  const active = activeTab.value === 'downloads' ? 'downloading' : 'uploading'
  return currentTasks.value.reduce(
    (total, task) => total + (task.status === active ? (task.speedBps ?? 0) : 0),
    0
  )
})

const hasStartableAll = computed(() => currentTasks.value.some(isStartable))
const hasPausableAll = computed(() => currentTasks.value.some(isPausable))
const hasCompletedAll = computed(() => currentTasks.value.some((t) => t.status === 'completed'))
const canStartSelected = computed(() => selectedTasks.value.some(isStartable))
const canPauseSelected = computed(() => selectedTasks.value.some(isPausable))
const canCancelSelected = computed(() => selectedTasks.value.some(isCancelable))
const singleSelected = computed(() =>
  selectedTasks.value.length === 1 ? selectedTasks.value[0] : null
)
const canRevealSelected = computed(() => {
  const task = singleSelected.value
  if (!task) return false
  return isDownloadTask(task) ? task.status === 'completed' : true
})

const formatSpeed = (bps: number) => `${formatBytes(bps)}/s`
const taskPercent = (task: TransferTask) =>
  isDownloadTask(task) ? dl.downloadPercent(task) : ul.uploadPercent(task)
const taskStatusText = (task: TransferTask) =>
  isDownloadTask(task) ? dl.downloadStatusText(task) : ul.uploadStatusText(task)
const rowChecked = (task: TransferTask) => activeSelection.value.selectedIds.value.has(task.id)

function toggleSelected(task: TransferTask) {
  const sel = activeSelection.value
  const next = new Set(sel.selectedIds.value)
  if (next.has(task.id)) next.delete(task.id)
  else next.add(task.id)
  sel.selectedIds.value = next
}

function refreshAll() {
  void dl.syncDownloadSnapshot()
  void ul.syncUploadSnapshot()
}

function onRowContextMenu(event: MouseEvent, task: TransferTask) {
  const sel = activeSelection.value
  openRowCtxMenu(event, task, {
    isSelected: (entry) => sel.selectedIds.value.has(entry.id),
    selectOnly: (entry) => {
      sel.selectedIds.value = new Set([entry.id])
    }
  })
}

async function openOrRedownload(task: DownloadTaskView) {
  if (await dl.openDownloadedFile(task)) return
  dl.clearDownloadError()
  askConfirm({
    title: '文件不存在或无法打开',
    body: `任务「${task.fileName}」的本地文件无法打开（可能已被移动或删除）。是否重新下载该任务？`,
    confirmLabel: '重新下载',
    danger: false,
    run: () => dl.retryDownloadFlow(task)
  })
}

const pauseTaskFlow = (t: TransferTask) =>
  isDownloadTask(t) ? dl.pauseDownloadFlow(t) : ul.pauseUploadFlow(t)
const resumeTaskFlow = (t: TransferTask) =>
  isDownloadTask(t) ? dl.resumeDownloadFlow(t) : ul.resumeUploadFlow(t)
const cancelTaskFlow = (t: TransferTask) =>
  isDownloadTask(t) ? dl.cancelDownloadFlow(t) : ul.cancelUploadFlow(t)
const retryTaskFlow = (t: TransferTask) =>
  isDownloadTask(t) ? dl.retryDownloadFlow(t) : ul.retryUploadFlow(t)

async function runForSelected(
  pred: (t: TransferTask) => boolean,
  fn: (t: TransferTask) => Promise<void>
) {
  for (const task of selectedTasks.value) {
    if (pred(task)) await fn(task)
  }
}

const startSelected = () =>
  runForSelected(isStartable, (t) => (t.status === 'paused' ? resumeTaskFlow(t) : retryTaskFlow(t)))
const pauseSelected = () => runForSelected(isPausable, pauseTaskFlow)
const cancelSelected = () => runForSelected(isCancelable, cancelTaskFlow)

const startAll = () =>
  void (activeTab.value === 'downloads' ? dl.startAllDownloadsFlow() : ul.startAllUploadsFlow())
const pauseAll = () =>
  void (activeTab.value === 'downloads' ? dl.pauseAllDownloadsFlow() : ul.pauseAllUploadsFlow())

function openSelectedFolder() {
  const task = singleSelected.value
  if (!task) return
  void (isDownloadTask(task) ? dl.revealDownloadedFile(task) : ul.revealUploadedFile(task))
}

function pruneSelection(removed: string[]) {
  if (removed.length === 0) return
  const selectedIds = activeSelection.value.selectedIds
  const next = new Set(selectedIds.value)
  for (const id of removed) next.delete(id)
  selectedIds.value = next
}

function requestClearCompleted() {
  if (!hasCompletedAll.value) return
  askConfirm({
    title: '清空已完成任务',
    body:
      activeTab.value === 'downloads'
        ? '确定要清空所有已完成的下载任务吗？此操作不会删除已下载的本地文件。'
        : '确定要清空所有已完成的上传任务吗？此操作不会删除本地文件，仅移除任务记录。',
    confirmLabel: '清空已完成',
    danger: false,
    run: async () => {
      pruneSelection(
        activeTab.value === 'downloads'
          ? await dl.clearCompletedDownloadsFlow()
          : await ul.clearCompletedUploadsFlow()
      )
    }
  })
}

function requestRemoveSelected(deleteFile: boolean) {
  if (selectedTasks.value.length === 0) return
  const ids = selectedTasks.value.map((task) => task.id)
  askConfirm({
    title: deleteFile ? '移除任务并删除文件' : '移除任务',
    body: deleteFile
      ? `确定要移除选中的 ${ids.length} 个下载任务吗？\n注意：这将同时删除已下载的本地文件，此操作不可恢复！`
      : `确定要移除选中的 ${ids.length} 个任务吗？${
          activeTab.value === 'uploads'
            ? '进行中的任务会先停止再移除，不会删除本地源文件。'
            : '仅移除任务记录，不删除本地文件。'
        }`,
    confirmLabel: deleteFile ? '移除并删除文件' : '移除',
    danger: deleteFile,
    run: async () => {
      pruneSelection(
        activeTab.value === 'downloads'
          ? await dl.removeDownloadTasksFlow(ids, deleteFile)
          : await ul.removeUploadTasksFlow(ids)
      )
    }
  })
}

function onRowDblClick(task: TransferTask) {
  if (task.status === 'completed') {
    void (isDownloadTask(task) ? openOrRedownload(task) : ul.revealUploadedFile(task))
  } else if (isPausable(task)) {
    void pauseTaskFlow(task)
  } else if (task.status === 'paused') {
    void resumeTaskFlow(task)
  } else if (task.status === 'failed' || task.status === 'cancelled') {
    void retryTaskFlow(task)
  }
}

const onKeydown = createListKeydownHandler({
  onRefresh: refreshAll,
  onSelectAll: () => activeSelection.value.selectAllPage(),
  canDelete: () => selectedTasks.value.length > 0,
  onDelete: () => requestRemoveSelected(false)
})

onMounted(() => {
  refreshAll()
  window.addEventListener('keydown', onKeydown)
})

onUnmounted(() => {
  window.removeEventListener('keydown', onKeydown)
})

const ctxMenuOptions = computed((): Array<DropdownOption | DropdownDividerOption> => {
  const listActions: Array<DropdownOption | DropdownDividerOption> = [
    { label: '全部开始', key: 'start-all', disabled: !hasStartableAll.value },
    { label: '全部暂停', key: 'pause-all', disabled: !hasPausableAll.value },
    { label: '清空已完成', key: 'clear-completed', disabled: !hasCompletedAll.value }
  ]
  if (!ctxTarget.value) {
    return [
      ...listActions,
      { type: 'divider', key: 'd-refresh' },
      { label: '刷新', key: 'refresh' }
    ]
  }

  const options: Array<DropdownOption | DropdownDividerOption> = []
  const count = selectedTasks.value.length
  const single = singleSelected.value

  if (canStartSelected.value) {
    options.push({
      label: count > 1 ? `开始所选（${count}）` : single?.status === 'paused' ? '继续' : '重试',
      key: 'start-selected'
    })
  }
  if (canPauseSelected.value) {
    options.push({ label: count > 1 ? `暂停所选（${count}）` : '暂停', key: 'pause-selected' })
  }
  if (canCancelSelected.value) {
    options.push({ label: count > 1 ? `取消所选（${count}）` : '取消', key: 'cancel-selected' })
  }
  if (single && isDownloadTask(single) && single.status === 'completed') {
    if (options.length > 0) options.push({ type: 'divider', key: 'd-file' })
    options.push({ label: '打开文件', key: 'open' })
    options.push({ label: '打开所在文件夹', key: 'reveal' })
  } else if (single && !isDownloadTask(single)) {
    if (options.length > 0) options.push({ type: 'divider', key: 'd-file' })
    options.push({ label: '打开所在文件夹', key: 'reveal' })
  }
  if (options.length > 0) options.push({ type: 'divider', key: 'd-remove' })
  options.push({ label: count > 1 ? `移除所选（${count}）…` : '移除…', key: 'remove' })
  if (activeTab.value === 'downloads') {
    options.push({
      label: count > 1 ? `移除所选并删文件（${count}）…` : '移除并删除文件…',
      key: 'remove-with-file'
    })
  }
  options.push(
    { type: 'divider', key: 'd-all' },
    ...listActions,
    { type: 'divider', key: 'd-refresh' },
    { label: '刷新', key: 'refresh' }
  )
  return options
})

const ctxActions: Record<string, () => void> = {
  refresh: refreshAll,
  'start-selected': () => void startSelected(),
  'pause-selected': () => void pauseSelected(),
  'cancel-selected': () => void cancelSelected(),
  open: () => {
    const task = singleSelected.value
    if (task && isDownloadTask(task)) void openOrRedownload(task)
  },
  reveal: openSelectedFolder,
  remove: () => requestRemoveSelected(false),
  'remove-with-file': () => requestRemoveSelected(true),
  'start-all': startAll,
  'pause-all': pauseAll,
  'clear-completed': requestClearCompleted
}

function onCtxMenuSelect(key: string | number) {
  closeCtxMenu()
  ctxActions[String(key)]?.()
}
</script>

<template>
  <main class="files-page">
    <header role="tablist" aria-label="传输管理" class="transfer-tabs">
      <button
        v-for="tab in [
          ['downloads', '下载管理'],
          ['uploads', '上传管理']
        ] as const"
        :key="tab[0]"
        type="button"
        role="tab"
        :aria-selected="activeTab === tab[0]"
        @click="activeTab = tab[0]"
        :class="['transfer-tab', activeTab === tab[0] ? 'is-active' : undefined]"
      >
        {{ tab[1] }}
      </button>
    </header>

    <section
      aria-label="传输操作"
      :class="['files-actions', 'files-actions--plain', 'transfer-actions']"
    >
      <button type="button" :disabled="!hasStartableAll" @click="startAll" class="files-action">
        全部开始
      </button>
      <button type="button" :disabled="!hasPausableAll" @click="pauseAll" class="files-action">
        全部暂停
      </button>
      <button
        type="button"
        :disabled="!canStartSelected"
        @click="startSelected"
        class="files-action"
      >
        开始
      </button>
      <button
        type="button"
        :disabled="!canPauseSelected"
        @click="pauseSelected"
        class="files-action"
      >
        暂停
      </button>
      <button
        type="button"
        :disabled="!hasCompletedAll"
        @click="requestClearCompleted"
        class="files-action"
      >
        清空已完成
      </button>
      <button
        type="button"
        :disabled="selectedTasks.length === 0"
        @click="requestRemoveSelected(false)"
        class="files-action"
      >
        移除
      </button>
      <button
        v-if="activeTab === 'downloads'"
        type="button"
        :disabled="selectedTasks.length === 0"
        @click="requestRemoveSelected(true)"
        class="files-action"
      >
        移除并删除文件
      </button>
      <button
        type="button"
        :disabled="!canRevealSelected"
        @click="openSelectedFolder"
        class="files-action"
      >
        打开文件夹
      </button>
      <button type="button" title="刷新下载与上传任务" @click="refreshAll" class="files-action">
        <AppIcon name="refresh" />
        刷新
      </button>
      <span v-if="totalSpeedBps > 0" class="files-count"
        >总速度: {{ formatSpeed(totalSpeedBps) }}</span
      >
    </section>

    <p v-if="currentError" class="error-banner">{{ currentError.message }}</p>

    <section
      v-if="currentTasks.length"
      :aria-label="activeTab === 'downloads' ? '下载任务' : '上传任务'"
      :class="['files-table-wrap', 'transfer-table-panel']"
    >
      <div @contextmenu="onEmptyContextMenu" class="files-table-scroll">
        <table :class="['files-table', 'transfer-table']">
          <thead>
            <tr>
              <th style="width: 40px"></th>
              <th>文件名</th>
              <th style="width: 84px" class="files-cell-center">大小</th>
              <th style="width: 190px" class="files-cell-center">进度</th>
              <th style="width: 96px" class="files-cell-center">速度</th>
              <th style="width: 84px" class="files-cell-center">状态</th>
              <th style="width: 190px"></th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="task in currentTasks"
              :key="task.id"
              @click="toggleSelected(task)"
              @dblclick="onRowDblClick(task)"
              @contextmenu="onRowContextMenu($event, task)"
              :class="[rowChecked(task) ? 'is-selected' : undefined]"
            >
              <td @click.stop @dblclick.stop>
                <n-checkbox
                  size="small"
                  :checked="rowChecked(task)"
                  @update:checked="() => toggleSelected(task)"
                />
              </td>
              <td>
                <span class="files-name-cell">
                  <AppIcon name="file" class="files-file-icon" />
                  <span class="files-name-stack">
                    <span
                      :title="isDownloadTask(task) ? task.fileName : task.localPath"
                      class="item-name"
                      >{{
                        isDownloadTask(task) ? task.fileName : task.relativePath || task.fileName
                      }}</span
                    >
                    <span
                      v-if="task.status === 'failed' && task.error"
                      :title="task.error.message"
                      class="transfer-task-error"
                      >{{ task.error.message }}</span
                    >
                    <span
                      v-else
                      :title="isDownloadTask(task) ? task.destination : task.localPath"
                      :class="['files-name-url', 'transfer-name-clip']"
                      >{{ isDownloadTask(task) ? task.destination : task.localPath }}</span
                    >
                  </span>
                </span>
              </td>
              <td :class="['files-cell-center', 'files-cell-num']">
                {{ task.bytesTotal > 0 ? formatBytes(task.bytesTotal) : '—' }}
              </td>
              <td class="transfer-progress-cell">
                <span
                  v-if="!isDownloadTask(task) && task.status === 'hashing'"
                  class="transfer-progress-meta"
                >
                  正在准备…
                </span>
                <template v-else-if="task.bytesTotal > 0">
                  <n-progress type="line" :percentage="taskPercent(task)" :show-indicator="false" />
                  <span class="transfer-progress-meta">
                    {{ taskPercent(task) }}% · {{ formatBytes(task.bytesDone) }} /
                    {{ formatBytes(task.bytesTotal) }}
                    <template v-if="!isDownloadTask(task) && task.instant"> · 秒传</template>
                  </span>
                </template>
                <span v-else-if="task.status === 'paused'" class="transfer-progress-meta">
                  已暂停，已下载分片会保留
                </span>
                <span v-else-if="task.status === 'completed'" class="transfer-progress-meta">
                  已完成
                </span>
                <span v-else-if="task.status === 'failed'" class="transfer-progress-meta">
                  任务失败
                </span>
                <span v-else-if="task.status === 'cancelled'" class="transfer-progress-meta">
                  已取消
                </span>
                <span v-else class="transfer-progress-meta">等待任务开始…</span>
              </td>
              <td class="files-cell-center">
                {{
                  (isDownloadTask(task)
                    ? task.status === 'downloading'
                    : task.status === 'uploading') && (task.speedBps ?? 0) > 0
                    ? formatSpeed(task.speedBps ?? 0)
                    : '—'
                }}
              </td>
              <td class="files-cell-center">
                <span :class="['download-status', 'transfer-status', `status--${task.status}`]">{{
                  taskStatusText(task)
                }}</span>
              </td>
              <td @click.stop @dblclick.stop>
                <div class="transfer-task-actions">
                  <n-button
                    v-if="isPausable(task)"
                    secondary
                    size="small"
                    @click="pauseTaskFlow(task)"
                  >
                    暂停
                  </n-button>
                  <n-button
                    v-if="task.status === 'paused'"
                    secondary
                    size="small"
                    @click="resumeTaskFlow(task)"
                  >
                    继续
                  </n-button>
                  <n-button
                    v-if="isCancelable(task)"
                    secondary
                    size="small"
                    @click="cancelTaskFlow(task)"
                  >
                    取消
                  </n-button>
                  <n-button
                    v-if="task.status === 'cancelled' || task.status === 'failed'"
                    secondary
                    size="small"
                    @click="retryTaskFlow(task)"
                  >
                    重试
                  </n-button>
                  <template v-if="task.status === 'completed'">
                    <n-button
                      v-if="isDownloadTask(task)"
                      secondary
                      size="small"
                      @click="openOrRedownload(task)"
                    >
                      打开文件
                    </n-button>
                    <n-button
                      secondary
                      size="small"
                      @click="
                        isDownloadTask(task)
                          ? dl.revealDownloadedFile(task)
                          : ul.revealUploadedFile(task)
                      "
                    >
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

    <ListEmptyState
      v-else
      :variant="activeTab === 'downloads' ? 'download' : 'upload'"
      :title="activeTab === 'downloads' ? '暂无下载任务' : '暂无上传任务'"
      @contextmenu="onEmptyContextMenu"
      class="transfer-empty"
    >
      <template v-if="activeTab === 'downloads'">
        <template v-if="!authenticated">登录后可以从文件列表中选择文件进行下载</template>
        <template v-else>还没有添加任何下载任务<br />可以从文件列表中选择文件进行下载</template>
      </template>
      <template v-else>
        <template v-if="!authenticated">登录后可以在主页当前目录上传文件</template>
        <template v-else
          >还没有添加上传任务<br />可以在主页当前目录点击「上传文件」加入队列</template
        >
      </template>
    </ListEmptyState>

    <footer class="files-bottom-bar">
      <button
        type="button"
        :disabled="currentTasks.length === 0"
        @click="activeSelection.selectAllPage()"
        class="files-link-btn"
      >
        全选
      </button>
      <button
        type="button"
        :disabled="currentTasks.length === 0"
        @click="activeSelection.invertSelection()"
        class="files-link-btn"
      >
        反选
      </button>
      <span class="files-count">共 {{ currentTasks.length }} 个</span>
      <span v-if="selectedTasks.length" :class="['files-count', 'files-count--selected']">
        已选 {{ selectedTasks.length }} 项<template v-if="selectedBytes > 0"
          >，共 {{ formatBytes(selectedBytes) }}</template
        >
      </span>
      <button
        v-if="selectedTasks.length"
        type="button"
        @click="activeSelection.clearSelection()"
        class="files-link-btn"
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

<style lang="less" scoped>
@import './transfer.less';
</style>
