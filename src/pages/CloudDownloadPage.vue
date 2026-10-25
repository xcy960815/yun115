<script setup lang="ts">
import { getCurrentWebview } from '@tauri-apps/api/webview'
import {
  NButton,
  NCheckbox,
  NDropdown,
  NInput,
  NModal,
  NSpin,
  type DropdownDividerOption,
  type DropdownOption
} from 'naive-ui'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import {
  addOfflineBt,
  addOfflineUrls,
  cancelOfflineTorrentPreview,
  clearOfflineTasks,
  confirmOfflineTorrentLocal,
  createFolder,
  deleteOfflineTask,
  fetchOfflineQuota,
  listFiles,
  listOfflineTasks,
  pickOfflineLinkFile,
  pickTorrentFiles,
  previewOfflineBt,
  previewOfflineTorrentLocal,
  readLocalTextFile,
  toDesktopError,
  type AddOfflineBtResult,
  type AddOfflineTorrentLocalOutcome,
  type AddOfflineUrlOutcome,
  type CloudFile,
  type CloudPath,
  type DesktopError,
  type OfflineClearFlag,
  type OfflineQuota,
  type OfflineTask,
  type TorrentPreview
} from '../api/desktop'
import { useConfirm } from '../composables/useConfirm'
import { bumpOfflineActiveCount } from '../composables/useOfflineActiveCount'
import { useSession } from '../composables/useSession'
import { formatBytes, formatDate } from '../utils/format'

const { authenticated, liveAccessError, handleAuthError } = useSession()
const { askConfirm } = useConfirm()

const tasks = ref<OfflineTask[]>([])
const page = ref(1)
const pageCount = ref(0)
const count = ref(0)
const hasMore = ref(false)
const loading = ref(false)
const listError = ref<DesktopError | null>(null)
let listRequest = 0

const quota = ref<OfflineQuota | null>(null)
const quotaError = ref<DesktopError | null>(null)

const urlInput = ref('')
const wpPathId = ref('0')
const writing = ref(false)
const writeError = ref<DesktopError | null>(null)
const addOutcomes = ref<AddOfflineUrlOutcome[] | null>(null)

const torrentFileId = ref('')
const btResult = ref<AddOfflineBtResult | null>(null)
const torrentLocalOutcomes = ref<AddOfflineTorrentLocalOutcome[] | null>(null)

type TorrentPreviewSource =
  { kind: 'cloud'; torrentFileId: string } | { kind: 'local'; sessionId: string; path: string }

const torrentPreview = ref<TorrentPreview | null>(null)
const torrentPreviewSource = ref<TorrentPreviewSource | null>(null)
const torrentWanted = ref<Set<number>>(new Set())
const previewingTorrent = ref(false)

const selectedHashes = ref<Set<string>>(new Set())

const ctxMenuShow = ref(false)
const ctxMenuX = ref(0)
const ctxMenuY = ref(0)
const ctxTarget = ref<OfflineTask | null>(null)

const selectedTasks = computed(() =>
  tasks.value.filter((task) => selectedHashes.value.has(task.infoHash))
)

const quotaLabel = computed(() => {
  if (!quota.value) return null
  const remaining =
    quota.value.surplus !== null
      ? quota.value.surplus
      : Math.max(0, quota.value.count - quota.value.used)
  return `配额剩 ${remaining} / 总 ${quota.value.count}（已用 ${quota.value.used}）`
})

const loggedOut = computed(() => !authenticated.value)

const torrentWantedCount = computed(() => torrentWanted.value.size)
const torrentAllSelected = computed(() => {
  const files = torrentPreview.value?.files ?? []
  return files.length > 0 && files.every((file) => torrentWanted.value.has(file.index))
})
const torrentWantedSize = computed(() => {
  const files = torrentPreview.value?.files ?? []
  let total = 0
  for (const file of files) {
    if (torrentWanted.value.has(file.index)) total += file.size
  }
  return total
})

const addMenuOptions = [
  { label: '添加链接任务', key: 'add-urls' },
  { label: '添加 BT 种子任务', key: 'add-bt' }
]

const addModalOpen = ref(false)
const addMode = ref<'urls' | 'bt'>('urls')
const compactMode = ref(false)
const dropActive = ref(false)
let dropUnlisten: (() => void) | null = null

const txtCreateFolder = ref(false)
const txtSourceName = ref('')

const folderPickerOpen = ref(false)
const folderPickerId = ref('0')
const folderPickerPath = ref<CloudPath[]>([{ id: '0', name: '根目录' }])
const folderPickerDirs = ref<CloudFile[]>([])
const folderPickerLoading = ref(false)
const folderPickerError = ref<DesktopError | null>(null)

function openAddModal(mode: 'urls' | 'bt') {
  addMode.value = mode
  addModalOpen.value = true
  writeError.value = null
  addOutcomes.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
}

function onAddMenuSelect(key: string | number) {
  openAddModal(key === 'add-bt' ? 'bt' : 'urls')
}

function closeAddModal() {
  if (writing.value || previewingTorrent.value) return
  addModalOpen.value = false
}

/** 关闭弹层后清掉临时预览与结果；本地种子暂存由 clearTorrentPreview 释放。 */
function onAddModalClosed() {
  // 关闭动画期间可能已重新打开，避免清掉新弹层的状态。
  if (addModalOpen.value) return
  addOutcomes.value = null
  writeError.value = null
  folderPickerOpen.value = false
  txtCreateFolder.value = false
  txtSourceName.value = ''
  dropActive.value = false
  void clearTorrentPreview()
}

onMounted(() => {
  if (authenticated.value) {
    void refreshAll()
  }
  void setupModalDrop()
})

onUnmounted(() => {
  dropUnlisten?.()
  dropUnlisten = null
})

watch(authenticated, (value) => {
  if (value) void refreshAll()
})

async function refreshAll() {
  await Promise.all([loadTasks(1), loadQuota()])
  bumpOfflineActiveCount()
}

async function loadQuota() {
  const gate = liveAccessError()
  if (gate) {
    quotaError.value = gate
    return
  }
  quotaError.value = null
  try {
    quota.value = await fetchOfflineQuota()
  } catch (error) {
    const normalized = toDesktopError(error)
    quotaError.value = normalized
    await handleAuthError(normalized)
  }
}

async function loadTasks(nextPage: number) {
  const gate = liveAccessError()
  if (gate) {
    listError.value = gate
    return
  }
  const request = ++listRequest
  loading.value = true
  listError.value = null
  try {
    const result = await listOfflineTasks({ page: nextPage })
    if (request !== listRequest) return
    tasks.value = result.tasks
    page.value = result.page
    pageCount.value = result.pageCount
    count.value = result.count
    hasMore.value = result.hasMore
    selectedHashes.value = new Set()
  } catch (error) {
    if (request !== listRequest) return
    const normalized = toDesktopError(error)
    listError.value = normalized
    await handleAuthError(normalized)
  } finally {
    if (request === listRequest) loading.value = false
  }
}

function rowChecked(task: OfflineTask) {
  return selectedHashes.value.has(task.infoHash)
}

function toggleSelected(task: OfflineTask) {
  const next = new Set(selectedHashes.value)
  if (next.has(task.infoHash)) next.delete(task.infoHash)
  else next.add(task.infoHash)
  selectedHashes.value = next
}

function selectAllPage() {
  selectedHashes.value = new Set(tasks.value.map((task) => task.infoHash))
}

function invertSelection() {
  const next = new Set<string>()
  for (const task of tasks.value) {
    if (!selectedHashes.value.has(task.infoHash)) next.add(task.infoHash)
  }
  selectedHashes.value = next
}

function statusLabel(status: number): string {
  if (status === -1) return '失败'
  if (status === 0) return '分配中'
  if (status === 1) return '下载中'
  if (status === 2) return '已完成'
  return `未知(${status})`
}

function parseUrlInput(raw: string): string[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0)
}

async function submitUrls() {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  const urls = parseUrlInput(urlInput.value)
  if (urls.length === 0) {
    writeError.value = { code: 'INVALID_QUERY', message: '请输入至少一个下载链接' }
    return
  }
  writing.value = true
  writeError.value = null
  addOutcomes.value = null
  try {
    const folderId = await resolveSaveFolderId()
    if (!folderId) return
    const result = await addOfflineUrls(urls, folderId)
    addOutcomes.value = result.outcomes
    const succeeded = result.outcomes.filter((item) => item.ok).length
    if (succeeded > 0) {
      urlInput.value = ''
      txtSourceName.value = ''
      await refreshAll()
    }
    if (result.outcomes.length > 0 && succeeded === result.outcomes.length) {
      addModalOpen.value = false
    }
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

function applyTorrentPreview(preview: TorrentPreview, source: TorrentPreviewSource) {
  torrentPreview.value = preview
  torrentPreviewSource.value = source
  const next = new Set<number>()
  for (const file of preview.files) {
    if (file.selected) next.add(file.index)
  }
  // 若接口默认全不选，则预勾选全部，便于一键添加。
  if (next.size === 0) {
    for (const file of preview.files) next.add(file.index)
  }
  torrentWanted.value = next
}

async function clearTorrentPreview() {
  const source = torrentPreviewSource.value
  torrentPreview.value = null
  torrentPreviewSource.value = null
  torrentWanted.value = new Set()
  if (source?.kind === 'local') {
    try {
      await cancelOfflineTorrentPreview()
    } catch {
      // 取消预览失败不影响主流程
    }
  }
}

function toggleTorrentFile(index: number) {
  const next = new Set(torrentWanted.value)
  if (next.has(index)) next.delete(index)
  else next.add(index)
  torrentWanted.value = next
}

function toggleTorrentSelectAll() {
  const files = torrentPreview.value?.files ?? []
  if (torrentAllSelected.value) torrentWanted.value = new Set()
  else torrentWanted.value = new Set(files.map((file) => file.index))
}

async function previewBtFromCloud() {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  const fileId = torrentFileId.value.trim()
  if (!fileId) {
    writeError.value = { code: 'INVALID_QUERY', message: '请填写网盘中的种子文件 ID' }
    return
  }
  previewingTorrent.value = true
  writeError.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
  await clearTorrentPreview()
  try {
    const preview = await previewOfflineBt(fileId)
    applyTorrentPreview(preview, { kind: 'cloud', torrentFileId: fileId })
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    previewingTorrent.value = false
  }
}

async function previewBtFromLocal() {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  previewingTorrent.value = true
  writeError.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
  await clearTorrentPreview()
  try {
    const paths = await pickTorrentFiles()
    const localPath = paths?.[0]
    if (!localPath) return
    const result = await previewOfflineTorrentLocal(localPath, wpPathId.value.trim() || '0')
    applyTorrentPreview(result.preview, {
      kind: 'local',
      sessionId: result.sessionId,
      path: result.path
    })
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    previewingTorrent.value = false
  }
}

async function confirmTorrentAdd() {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  const preview = torrentPreview.value
  const source = torrentPreviewSource.value
  if (!preview || !source) {
    writeError.value = { code: 'INVALID_QUERY', message: '请先解析种子文件列表' }
    return
  }
  const wanted = Array.from(torrentWanted.value).sort((a, b) => a - b)
  if (wanted.length === 0) {
    writeError.value = { code: 'INVALID_QUERY', message: '请至少勾选一个文件' }
    return
  }
  writing.value = true
  writeError.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
  try {
    if (source.kind === 'cloud') {
      btResult.value = await addOfflineBt(
        source.torrentFileId,
        wpPathId.value.trim() || '0',
        wanted
      )
      torrentFileId.value = ''
      await clearTorrentPreview()
      await refreshAll()
      addModalOpen.value = false
    } else {
      const outcome = await confirmOfflineTorrentLocal(source.sessionId, wanted)
      torrentLocalOutcomes.value = [outcome]
      torrentPreviewSource.value = null
      torrentPreview.value = null
      torrentWanted.value = new Set()
      if (outcome.ok) {
        btResult.value = outcome.result
        await refreshAll()
        addModalOpen.value = false
      } else if (outcome.error) {
        writeError.value = outcome.error
      }
    }
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

async function setupModalDrop() {
  dropUnlisten?.()
  dropUnlisten = null
  try {
    dropUnlisten = await getCurrentWebview().onDragDropEvent((event) => {
      const kind = event.payload.type
      if (!addModalOpen.value) {
        dropActive.value = false
        return
      }
      if (kind === 'enter' || kind === 'over') {
        dropActive.value = true
        return
      }
      if (kind === 'leave') {
        dropActive.value = false
        return
      }
      if (kind === 'drop') {
        dropActive.value = false
        const paths = event.payload.paths ?? []
        void handleDroppedPaths(paths)
      }
    })
  } catch {
    // 浏览器预览无 webview 拖放；忽略。
  }
}

function fileStem(path: string): string {
  const base = path.split(/[/\\]/).pop() || path
  return base.replace(/\.[^.]+$/, '') || base
}

async function handleDroppedPaths(paths: string[]) {
  if (writing.value || previewingTorrent.value || loggedOut.value) return
  const torrent = paths.find((p) => p.toLowerCase().endsWith('.torrent'))
  const txt = paths.find((p) => p.toLowerCase().endsWith('.txt'))
  if (torrent) {
    addMode.value = 'bt'
    await previewBtFromPath(torrent)
    return
  }
  if (txt) {
    addMode.value = 'urls'
    await loadTxtLinks(txt)
    return
  }
  writeError.value = {
    code: 'INVALID_QUERY',
    message: '请拖入 .torrent 种子或包含下载链接的 .txt 文件'
  }
}

async function previewBtFromPath(localPath: string) {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  previewingTorrent.value = true
  writeError.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
  await clearTorrentPreview()
  try {
    const result = await previewOfflineTorrentLocal(localPath, wpPathId.value.trim() || '0')
    applyTorrentPreview(result.preview, {
      kind: 'local',
      sessionId: result.sessionId,
      path: result.path
    })
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    previewingTorrent.value = false
  }
}

async function loadTxtLinks(localPath: string) {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  writeError.value = null
  try {
    const content = await readLocalTextFile(localPath)
    urlInput.value = content.trim()
    txtSourceName.value = fileStem(localPath)
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  }
}

async function pickTxtLinks() {
  const path = await pickOfflineLinkFile()
  if (!path) return
  addMode.value = 'urls'
  await loadTxtLinks(path)
}

async function openFolderPicker() {
  folderPickerOpen.value = true
  folderPickerId.value = wpPathId.value.trim() || '0'
  folderPickerPath.value = [{ id: '0', name: '根目录' }]
  await loadFolderPicker(folderPickerId.value)
}

async function loadFolderPicker(folderId: string) {
  const gate = liveAccessError()
  if (gate) {
    folderPickerError.value = gate
    return
  }
  folderPickerLoading.value = true
  folderPickerError.value = null
  try {
    const page = await listFiles({
      folderId,
      offset: 0,
      limit: 200,
      order: 'file_name',
      ascending: true,
      filter: 'all'
    })
    folderPickerId.value = folderId
    folderPickerPath.value =
      page.path.length > 0
        ? page.path
        : [{ id: folderId, name: folderId === '0' ? '根目录' : folderId }]
    folderPickerDirs.value = page.files.filter((file) => file.isDirectory)
  } catch (error) {
    const normalized = toDesktopError(error)
    folderPickerError.value = normalized
    await handleAuthError(normalized)
  } finally {
    folderPickerLoading.value = false
  }
}

function enterFolderPickerDir(file: CloudFile) {
  void loadFolderPicker(file.id)
}

function goFolderPickerPath(item: CloudPath) {
  void loadFolderPicker(item.id)
}

function confirmFolderPicker() {
  wpPathId.value = folderPickerId.value
  folderPickerOpen.value = false
}

async function resolveSaveFolderId(): Promise<string | null> {
  let target = wpPathId.value.trim() || '0'
  if (txtCreateFolder.value && txtSourceName.value) {
    const name = txtSourceName.value.slice(0, 255)
    try {
      const created = await createFolder(target, name)
      target = created.id
      wpPathId.value = created.id
      txtCreateFolder.value = false
    } catch (error) {
      const normalized = toDesktopError(error)
      writeError.value = normalized
      await handleAuthError(normalized)
      return null
    }
  }
  return target
}

function requestDeleteSelected(deleteSourceFile: boolean) {
  if (selectedTasks.value.length === 0) return
  const targets = selectedTasks.value.slice()
  askConfirm({
    title: deleteSourceFile ? '删除任务并删除源文件' : '删除云下载任务',
    body:
      `确认删除选中的 ${targets.length} 个任务？` +
      (deleteSourceFile
        ? ' 将同时尝试删除任务对应的云端源文件（若有），此操作不可恢复。'
        : ' 仅移除任务记录，不删除已下载到网盘的文件。'),
    confirmLabel: deleteSourceFile ? '删除任务与源文件' : '删除任务',
    danger: true,
    run: async () => {
      writing.value = true
      writeError.value = null
      try {
        for (const task of targets) {
          await deleteOfflineTask(task.infoHash, deleteSourceFile)
        }
        await loadTasks(1)
        bumpOfflineActiveCount()
      } finally {
        writing.value = false
      }
    }
  })
}

function withFileSuffix(flag: OfflineClearFlag): string {
  return flag === 'doneWithFile' || flag === 'allWithFile' ? '任务对应的云端源文件会一并删除，' : ''
}

function requestClear(flag: OfflineClearFlag) {
  const labels: Record<OfflineClearFlag, string> = {
    done: '已完成',
    failed: '失败',
    inProgress: '进行中',
    all: '全部',
    doneWithFile: '已完成（含源文件）',
    allWithFile: '全部（含源文件）'
  }
  askConfirm({
    title: `清空${labels[flag]}任务`,
    body:
      flag === 'all' || flag === 'allWithFile'
        ? `确认清空全部云下载任务？进行中的任务也会被清除${withFileSuffix(flag)}，此操作不可恢复。`
        : `确认清空所有「${labels[flag]}」状态的云下载任务？${withFileSuffix(flag)}此操作不可恢复。`,
    confirmLabel: `清空${labels[flag]}`,
    danger: true,
    run: async () => {
      writing.value = true
      writeError.value = null
      try {
        await clearOfflineTasks(flag)
        await loadTasks(1)
        bumpOfflineActiveCount()
      } finally {
        writing.value = false
      }
    }
  })
}

function openCtxMenu(event: MouseEvent) {
  ctxMenuX.value = event.clientX
  ctxMenuY.value = event.clientY
  ctxMenuShow.value = true
}

function onRowContextMenu(event: MouseEvent, task: OfflineTask) {
  event.preventDefault()
  event.stopPropagation()
  if (!selectedHashes.value.has(task.infoHash)) {
    selectedHashes.value = new Set([task.infoHash])
  }
  ctxTarget.value = task
  openCtxMenu(event)
}

function onEmptyContextMenu(event: MouseEvent) {
  event.preventDefault()
  ctxTarget.value = null
  openCtxMenu(event)
}

const ctxMenuOptions = computed((): Array<DropdownOption | DropdownDividerOption> => {
  const busy = writing.value || loading.value || loggedOut.value
  const options: Array<DropdownOption | DropdownDividerOption> = []

  if (ctxTarget.value && selectedTasks.value.length > 0) {
    const count = selectedTasks.value.length
    options.push({
      label: count > 1 ? `删除所选（${count}）…` : '删除任务…',
      key: 'delete',
      disabled: busy
    })
    options.push({
      label: count > 1 ? `删除所选并删源文件（${count}）…` : '删除任务与源文件…',
      key: 'delete-with-file',
      disabled: busy
    })
    options.push({ type: 'divider', key: 'd-clear' })
  }

  options.push({
    label: '清空已完成…',
    key: 'clear-done',
    disabled: busy
  })
  options.push({
    label: '清空失败…',
    key: 'clear-failed',
    disabled: busy
  })
  options.push({
    label: '清空进行中…',
    key: 'clear-in-progress',
    disabled: busy
  })
  options.push({
    label: '清空全部…',
    key: 'clear-all',
    disabled: busy
  })
  options.push({
    label: '清空已完成（含源文件）…',
    key: 'clear-done-with-file',
    disabled: busy
  })
  options.push({
    label: '清空全部（含源文件）…',
    key: 'clear-all-with-file',
    disabled: busy
  })
  options.push({ type: 'divider', key: 'd-refresh' })
  options.push({ label: '刷新', key: 'refresh', disabled: loading.value || loggedOut.value })
  return options
})

function onCtxMenuShowUpdate(show: boolean) {
  ctxMenuShow.value = show
}

function onCtxMenuSelect(key: string | number) {
  ctxMenuShow.value = false
  const action = String(key)

  switch (action) {
    case 'delete':
      requestDeleteSelected(false)
      break
    case 'delete-with-file':
      requestDeleteSelected(true)
      break
    case 'clear-done':
      requestClear('done')
      break
    case 'clear-failed':
      requestClear('failed')
      break
    case 'clear-in-progress':
      requestClear('inProgress')
      break
    case 'clear-all':
      requestClear('all')
      break
    case 'clear-done-with-file':
      requestClear('doneWithFile')
      break
    case 'clear-all-with-file':
      requestClear('allWithFile')
      break
    case 'refresh':
      void refreshAll()
      break
    default:
      break
  }
}
</script>

<template>
  <main class="files-page">
    <header class="files-title-row">
      <h1>云下载</h1>
      <span v-if="quotaLabel" class="files-title-caption">{{ quotaLabel }}</span>
      <span v-else-if="quotaError" class="files-title-caption">配额：{{ quotaError.message }}</span>
      <div class="files-crumbs-tools">
        <button
          type="button"
          class="files-tool-btn is-icon"
          :disabled="loading || writing || loggedOut"
          title="刷新"
          @click="refreshAll"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M19 12a7 7 0 1 1-2.05-4.95M19 4v3.5h-3.5"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
        <div class="cloud-add-split">
          <n-button type="primary" :disabled="loggedOut" @click="openAddModal('urls')">
            <span class="primary-btn-content">
              <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  d="M7.5 18h9a4 4 0 0 0 .4-8 5.5 5.5 0 0 0-10.5 1.6A3.5 3.5 0 0 0 7.5 18Z"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linejoin="round"
                />
                <path
                  d="M12 10v5m0 0 2.2-2.2M12 15l-2.2-2.2"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
              云下载
            </span>
          </n-button>
          <n-dropdown trigger="click" :options="addMenuOptions" @select="onAddMenuSelect">
            <button
              type="button"
              class="cloud-add-caret"
              :disabled="loggedOut"
              title="更多添加方式"
              aria-label="更多添加方式"
            >
              <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  d="m7 10 5 5 5-5"
                  stroke="currentColor"
                  stroke-width="1.8"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
            </button>
          </n-dropdown>
        </div>
      </div>
    </header>

    <section class="files-actions files-actions--plain" aria-label="云下载操作">
      <button
        type="button"
        class="files-action"
        :disabled="writing || selectedTasks.length === 0"
        @click="requestDeleteSelected(false)"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        删除任务…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || selectedTasks.length === 0"
        @click="requestDeleteSelected(true)"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M9 4h6m-8 3h10M7 7l-.7 11.3a1.6 1.6 0 0 0 1.6 1.7h8.2a1.6 1.6 0 0 0 1.6-1.7L17 7m-10 0 2-3h6l2 3"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        删除任务并删源文件…
      </button>

      <span class="files-action-divider" />

      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('done')"
      >
        清空已完成…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('failed')"
      >
        清空失败…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('inProgress')"
      >
        清空进行中…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('all')"
      >
        清空全部…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('doneWithFile')"
      >
        清空已完成（含源文件）…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('allWithFile')"
      >
        清空全部（含源文件）…
      </button>
    </section>

    <p v-if="writeError && !addModalOpen" class="error-banner">{{ writeError.message }}</p>

    <p v-if="listError" class="error-banner">
      {{ listError.message }}
      <n-button text type="primary" @click="loadTasks(1)">重试</n-button>
    </p>

    <section class="files-table-wrap">
      <n-spin :show="loading">
        <div v-if="tasks.length" class="files-table-scroll" @contextmenu="onEmptyContextMenu">
          <table class="files-table">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th class="files-cell-center" style="width: 88px">状态</th>
                <th class="files-cell-center" style="width: 72px">进度</th>
                <th class="files-cell-center" style="width: 104px">大小</th>
                <th class="files-cell-center" style="width: 140px">添加时间</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="task in tasks"
                :key="task.infoHash"
                :class="{ 'is-selected': rowChecked(task) }"
                @contextmenu="onRowContextMenu($event, task)"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(task)"
                    :disabled="loading"
                    @update:checked="() => toggleSelected(task)"
                  />
                </td>
                <td>
                  <span class="files-name-stack">
                    <span class="item-name" :title="task.name">{{
                      task.name || '（未命名任务）'
                    }}</span>
                    <span v-if="task.url" class="files-name-url" :title="task.url">{{
                      task.url
                    }}</span>
                  </span>
                </td>
                <td class="files-cell-center files-cell-muted">{{ statusLabel(task.status) }}</td>
                <td class="files-cell-center files-cell-num">
                  {{ Math.floor(task.percentDone) }}%
                </td>
                <td class="files-cell-center files-cell-num">
                  {{ task.size > 0 ? formatBytes(task.size) : '—' }}
                </td>
                <td class="files-cell-center files-cell-muted files-cell-num">
                  {{ formatDate(task.addTime) }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else-if="loading" class="spin-placeholder" />
        <div v-else class="files-empty" @contextmenu="onEmptyContextMenu">
          <svg viewBox="0 0 96 96" fill="none" aria-hidden="true">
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
          <strong>{{ loggedOut ? '未登录' : '暂无云下载任务' }}</strong>
          <p>
            <template v-if="loggedOut">登录后可添加云下载任务、查看配额与任务列表。</template>
            <template v-else> 还没有添加任何云下载任务<br />点击上方按钮开始添加任务 </template>
          </p>
        </div>
      </n-spin>

      <footer class="files-bottom-bar">
        <button
          type="button"
          class="files-link-btn"
          :disabled="loading || tasks.length === 0 || loggedOut"
          @click="selectAllPage"
        >
          全选
        </button>
        <button
          type="button"
          class="files-link-btn"
          :disabled="loading || tasks.length === 0 || loggedOut"
          @click="invertSelection"
        >
          反选
        </button>
        <span class="files-count">{{
          count === 0 ? '共 0 项' : `第 ${page} / ${Math.max(pageCount, 1)} 页，共 ${count} 项`
        }}</span>
        <button
          v-if="selectedTasks.length > 0"
          type="button"
          class="files-link-btn"
          :disabled="loading"
          @click="selectedHashes = new Set()"
        >
          清除
        </button>
        <div class="files-bottom-right">
          <button
            type="button"
            class="page-step"
            :disabled="page <= 1 || loading || loggedOut"
            title="上一页"
            @click="loadTasks(page - 1)"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m14 6-6 6 6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
          <button
            type="button"
            class="page-step"
            :disabled="!hasMore || loading || loggedOut"
            title="下一页"
            @click="loadTasks(page + 1)"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m10 6 6 6-6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
        </div>
      </footer>
    </section>

    <n-modal
      v-model:show="addModalOpen"
      :mask-closable="!writing && !previewingTorrent"
      :close-on-esc="!writing && !previewingTorrent"
      @after-leave="onAddModalClosed"
    >
      <section
        class="cloud-add-modal"
        :class="{ 'is-compact': compactMode, 'is-drop-active': dropActive }"
        role="dialog"
        aria-modal="true"
        aria-label="创建云下载任务"
      >
        <header class="cloud-add-head">
          <h2>创建云下载任务</h2>
          <div class="cloud-add-head-actions">
            <button
              type="button"
              class="files-link-btn"
              :disabled="writing || previewingTorrent"
              @click="compactMode = !compactMode"
            >
              {{ compactMode ? '标准模式' : '精简模式' }}
            </button>
            <button
              type="button"
              class="cloud-add-close"
              :disabled="writing || previewingTorrent"
              title="关闭"
              aria-label="关闭"
              @click="closeAddModal"
            >
              <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  d="m6 6 12 12M18 6 6 18"
                  stroke="currentColor"
                  stroke-width="1.8"
                  stroke-linecap="round"
                />
              </svg>
            </button>
          </div>
        </header>

        <div class="cloud-add-body">
          <div class="cloud-add-drop" :class="{ 'is-active': dropActive }" aria-label="拖放区域">
            <p>
              {{
                dropActive
                  ? '松开以添加 .torrent 或链接 .txt'
                  : '可将 .torrent 或包含链接的 .txt 拖放到此处'
              }}
            </p>
            <div class="cloud-add-drop-actions">
              <n-button
                secondary
                size="small"
                :disabled="writing || previewingTorrent || loggedOut"
                @click="pickTxtLinks"
              >
                选择 TXT…
              </n-button>
              <n-button
                secondary
                size="small"
                :disabled="writing || previewingTorrent || loggedOut"
                @click="
                  addMode = 'bt'
                  previewBtFromLocal()
                "
              >
                选择种子…
              </n-button>
            </div>
          </div>

          <label v-if="!compactMode || addMode === 'urls'" class="cloud-add-label">
            <span>下载链接</span>
            <n-input
              v-model:value="urlInput"
              type="textarea"
              :rows="compactMode ? 4 : 7"
              :disabled="writing || loggedOut"
              placeholder="支持 HTTP、HTTPS、FTP、磁力链接和电驴链接格式，通过换行可一次性添加多条链接！"
            />
          </label>

          <div class="cloud-add-folder">
            <span>保存到文件夹</span>
            <div class="cloud-add-folder-row">
              <n-input
                v-model:value="wpPathId"
                inputmode="numeric"
                :disabled="writing || loggedOut"
                placeholder="0"
              />
              <n-button secondary :disabled="writing || loggedOut" @click="openFolderPicker">
                选择…
              </n-button>
            </div>
          </div>

          <label v-if="txtSourceName" class="cloud-add-txt-opt">
            <n-checkbox v-model:checked="txtCreateFolder" :disabled="writing || loggedOut">
              用 TXT「{{ txtSourceName }}」在保存目录下新建文件夹
            </n-checkbox>
          </label>

          <section v-if="folderPickerOpen" class="cloud-folder-picker" aria-label="选择保存目录">
            <header class="cloud-folder-picker__head">
              <strong>选择保存目录</strong>
              <button type="button" class="files-link-btn" @click="folderPickerOpen = false">
                收起
              </button>
            </header>
            <nav class="cloud-folder-picker__crumbs" aria-label="目录路径">
              <button
                v-for="(item, index) in folderPickerPath"
                :key="`${item.id}-${index}`"
                type="button"
                class="files-link-btn"
                :disabled="folderPickerLoading"
                @click="goFolderPickerPath(item)"
              >
                {{ item.name || item.id }}
              </button>
            </nav>
            <p v-if="folderPickerError" class="error-banner">{{ folderPickerError.message }}</p>
            <n-spin :show="folderPickerLoading">
              <ul v-if="folderPickerDirs.length" class="cloud-folder-picker__list">
                <li v-for="dir in folderPickerDirs" :key="dir.id">
                  <button
                    type="button"
                    class="cloud-folder-picker__item"
                    :disabled="folderPickerLoading"
                    @click="enterFolderPickerDir(dir)"
                  >
                    {{ dir.name }}
                  </button>
                </li>
              </ul>
              <p v-else-if="!folderPickerLoading" class="muted">此目录下没有子文件夹</p>
            </n-spin>
            <footer class="cloud-folder-picker__foot">
              <span class="muted">当前：{{ folderPickerId }}</span>
              <n-button type="primary" size="small" @click="confirmFolderPicker">
                使用此目录
              </n-button>
            </footer>
          </section>

          <div class="cloud-add-bt-toggle">
            <button
              type="button"
              class="files-link-btn"
              :disabled="writing || previewingTorrent"
              @click="addMode = addMode === 'bt' ? 'urls' : 'bt'"
            >
              {{ addMode === 'bt' ? '收起 BT 种子' : '添加 BT 种子' }}
            </button>
            <span class="muted">本地 .torrent 会先上传到保存目录</span>
          </div>

          <template v-if="addMode === 'bt'">
            <section class="cloud-add-bt" aria-label="添加 BT 种子任务">
              <label class="cloud-add-label">
                <span>网盘种子文件 ID</span>
                <n-input
                  v-model:value="torrentFileId"
                  inputmode="numeric"
                  :disabled="writing || previewingTorrent || loggedOut"
                  placeholder="云盘中 .torrent 的文件 ID"
                />
              </label>
              <div class="cloud-add-bt-actions">
                <n-button
                  type="primary"
                  secondary
                  :disabled="writing || previewingTorrent || loggedOut || !torrentFileId.trim()"
                  @click="previewBtFromCloud"
                >
                  {{ previewingTorrent ? '正在解析…' : '解析云盘种子' }}
                </n-button>
                <n-button
                  secondary
                  :disabled="writing || previewingTorrent || loggedOut"
                  @click="previewBtFromLocal"
                >
                  选择本地 .torrent…
                </n-button>
              </div>
            </section>

            <div v-if="torrentPreview" class="torrent-preview" aria-label="种子文件列表">
              <header class="torrent-preview__head">
                <div>
                  <strong>{{ torrentPreview.torrentName || '未命名种子' }}</strong>
                  <p class="muted">
                    共 {{ torrentPreview.fileCount }} 个文件 ·
                    {{ torrentPreview.fileSize > 0 ? formatBytes(torrentPreview.fileSize) : '—' }}
                    <template v-if="torrentPreviewSource?.kind === 'local'">
                      · 本地已暂存
                    </template>
                  </p>
                </div>
                <div class="form-actions">
                  <n-button secondary size="small" :disabled="writing" @click="clearTorrentPreview">
                    取消
                  </n-button>
                </div>
              </header>
              <p class="hint">
                已选 {{ torrentWantedCount }} 项
                <template v-if="torrentWantedSize > 0">
                  · {{ formatBytes(torrentWantedSize) }}
                </template>
              </p>
              <div class="torrent-preview__toolbar">
                <n-checkbox
                  class="torrent-preview__all"
                  :checked="torrentAllSelected"
                  :disabled="writing"
                  @update:checked="toggleTorrentSelectAll"
                >
                  全选
                </n-checkbox>
              </div>
              <ul class="torrent-file-list">
                <li v-for="file in torrentPreview.files" :key="file.index">
                  <label>
                    <n-checkbox
                      :checked="torrentWanted.has(file.index)"
                      :disabled="writing"
                      @update:checked="() => toggleTorrentFile(file.index)"
                    />
                    <span class="torrent-file-list__name">{{
                      file.path || `文件 #${file.index + 1}`
                    }}</span>
                    <span class="muted numeric">{{
                      file.size > 0 ? formatBytes(file.size) : '—'
                    }}</span>
                  </label>
                </li>
              </ul>
            </div>
          </template>

          <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
          <ul v-if="addOutcomes?.length" class="batch-failure-list" aria-label="链接添加结果">
            <li v-for="(outcome, index) in addOutcomes" :key="`${outcome.url}-${index}`">
              <span class="batch-failure-name">{{ outcome.ok ? '成功' : '失败' }}</span>
              <span class="muted">{{ outcome.url || '（未返回链接）' }}</span>
            </li>
          </ul>
          <p v-if="btResult" class="hint">
            已添加「{{ btResult.torrentName || btResult.infoHash }}」（{{ btResult.fileCount }}
            个文件）
          </p>
          <ul
            v-if="torrentLocalOutcomes?.length"
            class="batch-failure-list"
            aria-label="种子添加结果"
          >
            <li v-for="(outcome, index) in torrentLocalOutcomes" :key="`${outcome.path}-${index}`">
              <span class="batch-failure-name">{{ outcome.ok ? '成功' : '失败' }}</span>
              <span class="muted">{{
                outcome.result?.torrentName || outcome.path.split(/[/\\]/).pop() || outcome.path
              }}</span>
              <span v-if="outcome.error" class="muted"> — {{ outcome.error.message }}</span>
            </li>
          </ul>
        </div>

        <footer class="cloud-add-foot">
          <span v-if="quotaLabel" class="files-count">{{ quotaLabel }}</span>
          <span v-else-if="quotaError" class="files-count">配额：{{ quotaError.message }}</span>
          <div class="cloud-add-actions">
            <n-button
              v-if="addMode === 'urls'"
              type="primary"
              :disabled="writing || loggedOut || !urlInput.trim()"
              @click="submitUrls"
            >
              {{ writing ? '正在创建…' : '立即创建' }}
            </n-button>
            <n-button
              v-else
              type="primary"
              :disabled="writing || loggedOut || torrentWantedCount === 0"
              @click="confirmTorrentAdd"
            >
              {{ writing ? '正在创建…' : '立即创建' }}
            </n-button>
          </div>
        </footer>
      </section>
    </n-modal>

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
