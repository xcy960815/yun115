<script setup lang="ts">
import {
  NButton,
  NBreadcrumb,
  NBreadcrumbItem,
  NCheckbox,
  NDataTable,
  NDrawer,
  NDrawerContent,
  NEmpty,
  NInput,
  NSelect,
  NSpin,
  type DataTableColumns,
  type DataTableRowKey
} from 'naive-ui'
import { computed, h, onMounted, onUnmounted, ref, watch } from 'vue'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import {
  copyFiles,
  createFolder,
  deleteFiles,
  enqueueUploads,
  expandUploadPaths,
  getFileDetail,
  listFiles,
  moveFiles,
  pickDownloadDirectory,
  pickSaveDestination,
  pickUploadFiles,
  planFolderDownload,
  renameFile,
  searchFiles,
  setStar,
  startBatchDownload,
  startDownload,
  toDesktopError,
  type BatchDownloadOutcome,
  type BatchMutationResult,
  type CloudFile,
  type CloudPath,
  type DesktopError,
  type FileDetail,
  type FileFilter,
  type FileOrder
} from '../api/desktop'
import { useConfirm } from '../composables/useConfirm'
import { useDownloads } from '../composables/useDownloads'
import { useUploads } from '../composables/useUploads'
import { useSession } from '../composables/useSession'
import { formatBytes, formatDate } from '../utils/format'
import VideoPlayerModal from '../components/VideoPlayerModal.vue'

interface BatchFailure {
  name: string
  message: string
}
interface BatchNotice {
  added: number
  failures: BatchFailure[]
  truncated: boolean
  note: string | null
}
interface MutationFailure {
  name: string
  message: string
}
interface MutationNotice {
  title: string
  succeeded: number
  failures: MutationFailure[]
  unverified: number
  note: string | null
}
type PendingTransfer = {
  mode: 'move' | 'copy'
  ids: string[]
  names: Map<string, string>
}

const { authenticated, liveAccessError, handleAuthError } = useSession()
const { downloadStartError, savingPath, mergeDownloadView } = useDownloads()
const { uploadStartError, mergeUploadView } = useUploads()
const { askConfirm } = useConfirm()

const orderOptions = [
  { label: '名称', value: 'file_name' },
  { label: '大小', value: 'file_size' },
  { label: '修改时间', value: 'user_utime' }
]
const pageSizeOptions = [
  { label: '20', value: 20 },
  { label: '50', value: 50 },
  { label: '100', value: 100 }
]

const files = ref<CloudFile[]>([])
const path = ref<CloudPath[]>([])
const count = ref(0)
const offset = ref(0)
const pageSize = ref(50)
const hasMore = ref(false)
const folderId = ref('0')
const order = ref<FileOrder>('file_name')
const ascending = ref(true)
const filter = ref<FileFilter>('all')
const searchInput = ref('')
const searchKeyword = ref('')
const searchActive = ref(false)
const searchInCurrentFolder = ref(true)

const filterOptions = computed(() => {
  const base = [
    { label: '全部', value: 'all' },
    { label: '文档', value: 'document' },
    { label: '图片', value: 'image' },
    { label: '视频', value: 'video' }
  ]
  if (!searchActive.value) base.push({ label: '星标', value: 'starred' })
  return base
})
const filesLoading = ref(false)
const filesError = ref<DesktopError | null>(null)
let filesRequest = 0

const selected = ref<CloudFile | null>(null)
const detail = ref<FileDetail | null>(null)
const detailLoading = ref(false)
const detailError = ref<DesktopError | null>(null)
let detailRequest = 0

const playingFile = ref<CloudFile | null>(null)

const selectedIds = ref<Set<string>>(new Set())
const batchRunning = ref(false)
const uploadRunning = ref(false)
const dropActive = ref(false)
let dropUnlisten: (() => void) | null = null
const batchError = ref<DesktopError | null>(null)
const batchNotice = ref<BatchNotice | null>(null)
const planningFolderId = ref<string | null>(null)

const newFolderOpen = ref(false)
const newFolderName = ref('')
const writing = ref(false)
const writeError = ref<DesktopError | null>(null)
const mutationNotice = ref<MutationNotice | null>(null)
const pendingTransfer = ref<PendingTransfer | null>(null)
const renameDraft = ref('')

const selectedItems = computed(() => files.value.filter((file) => selectedIds.value.has(file.id)))
const downloadableSelected = computed(() => selectedItems.value.filter((file) => !file.isDirectory))
const currentFolderName = computed(() => {
  if (searchActive.value) return `搜索「${searchKeyword.value}」`
  return path.value[path.value.length - 1]?.name ?? '全部文件'
})
const canGoUp = computed(() => searchActive.value || path.value.length > 1)
const rangeLabel = computed(() => {
  if (count.value === 0) return '共 0 项'
  if (files.value.length === 0) return `共 ${count.value} 项`
  return `第 ${offset.value + 1}–${offset.value + files.value.length} 项，共 ${count.value} 项`
})

onMounted(() => {
  if (authenticated.value) void loadFiles(0)
  void setupDragDropUpload()
})

onUnmounted(() => {
  dropUnlisten?.()
  dropUnlisten = null
  dropActive.value = false
})

watch(authenticated, (value) => {
  if (value) void loadFiles(0)
})

function clearFileSelection() {
  selectedIds.value = new Set()
}

function closeBatchNotice() {
  batchNotice.value = null
  batchError.value = null
}

function closeMutationNotice() {
  mutationNotice.value = null
  writeError.value = null
}

function applyBatchOutcomes(outcomes: BatchDownloadOutcome[]) {
  let added = 0
  const failures: BatchFailure[] = []
  for (const outcome of outcomes) {
    if (outcome.task) {
      mergeDownloadView(outcome.task)
      added += 1
    }
    if (outcome.error) {
      failures.push({
        name: outcome.relativePath,
        message: outcome.error.message
      })
    }
  }
  return { added, failures }
}

async function startBatchDownloadFlow() {
  if (batchRunning.value || planningFolderId.value || downloadableSelected.value.length === 0) {
    return
  }
  const filesToDownload = downloadableSelected.value
  batchRunning.value = true
  batchError.value = null
  batchNotice.value = null
  try {
    const directory = await pickDownloadDirectory()
    if (!directory) return
    const outcomes = await startBatchDownload(
      directory,
      filesToDownload.map((file) => ({
        fileId: file.id,
        relativePath: file.name
      }))
    )
    const result = applyBatchOutcomes(outcomes)
    batchNotice.value = {
      added: result.added,
      failures: result.failures,
      truncated: false,
      note: null
    }
    selectedIds.value = new Set()
  } catch (error) {
    const normalized = toDesktopError(error)
    batchError.value = normalized
    await handleAuthError(normalized)
  } finally {
    batchRunning.value = false
  }
}

async function startFolderDownloadFlow(folder: CloudFile) {
  if (!folder.isDirectory || planningFolderId.value || batchRunning.value) return
  planningFolderId.value = folder.id
  batchError.value = null
  batchNotice.value = null
  try {
    const plan = await planFolderDownload(folder.id)
    if (plan.files.length === 0) {
      batchNotice.value = {
        added: 0,
        failures: [],
        truncated: false,
        note: '该文件夹内没有可下载的文件。'
      }
      return
    }
    const directory = await pickDownloadDirectory()
    if (!directory) return
    const outcomes = await startBatchDownload(
      directory,
      plan.files.map((file) => ({
        fileId: file.fileId,
        relativePath: file.relativePath
      }))
    )
    const result = applyBatchOutcomes(outcomes)
    batchNotice.value = {
      added: result.added,
      failures: result.failures,
      truncated: plan.truncated,
      note: null
    }
  } catch (error) {
    const normalized = toDesktopError(error)
    batchError.value = normalized
    await handleAuthError(normalized)
  } finally {
    planningFolderId.value = null
  }
}

async function startDownloadFlow(file: CloudFile) {
  if (savingPath.value) return
  savingPath.value = true
  downloadStartError.value = null
  try {
    const destination = await pickSaveDestination(file.name)
    if (!destination) return
    mergeDownloadView(await startDownload(file.id, destination))
  } catch (error) {
    downloadStartError.value = toDesktopError(error)
  } finally {
    savingPath.value = false
  }
}

async function loadFiles(nextOffset: number) {
  const gate = liveAccessError()
  if (gate) {
    filesError.value = gate
    return
  }
  const request = ++filesRequest
  filesLoading.value = true
  filesError.value = null
  try {
    const page = searchActive.value
      ? await searchFiles({
          keyword: searchKeyword.value,
          folderId: searchInCurrentFolder.value ? folderId.value : '',
          offset: nextOffset,
          limit: pageSize.value,
          filter: filter.value
        })
      : await listFiles({
          folderId: folderId.value,
          offset: nextOffset,
          limit: pageSize.value,
          order: order.value,
          ascending: ascending.value,
          filter: filter.value
        })
    if (request !== filesRequest) return
    files.value = page.files
    if (!searchActive.value) path.value = page.path
    count.value = page.count
    offset.value = page.offset
    pageSize.value = page.limit
    hasMore.value = page.hasMore
    selected.value = null
    detail.value = null
    selectedIds.value = new Set()
    downloadStartError.value = null
  } catch (error) {
    if (request !== filesRequest) return
    const normalized = toDesktopError(error)
    filesError.value = normalized
    await handleAuthError(normalized)
  } finally {
    if (request === filesRequest) filesLoading.value = false
  }
}

function submitSearch() {
  const keyword = searchInput.value.trim()
  if (!keyword) {
    clearSearch()
    return
  }
  searchKeyword.value = keyword
  searchActive.value = true
  if (filter.value === 'starred') filter.value = 'all'
  void loadFiles(0)
}

function clearSearch() {
  searchInput.value = ''
  searchKeyword.value = ''
  searchActive.value = false
  void loadFiles(0)
}

function reloadFirstPage() {
  void loadFiles(0)
}

function goRoot() {
  folderId.value = '0'
  if (searchActive.value) {
    searchInput.value = ''
    searchKeyword.value = ''
    searchActive.value = false
  }
  void loadFiles(0)
}

function goToPath(item: CloudPath) {
  folderId.value = item.id
  if (searchActive.value) {
    searchInput.value = ''
    searchKeyword.value = ''
    searchActive.value = false
  }
  void loadFiles(0)
}

function goUp() {
  if (searchActive.value) {
    clearSearch()
    return
  }
  if (!canGoUp.value) return
  folderId.value = path.value[path.value.length - 2]?.id ?? '0'
  void loadFiles(0)
}

function activateFile(file: CloudFile) {
  if (file.isDirectory) {
    folderId.value = file.id
    if (searchActive.value) {
      searchInput.value = ''
      searchKeyword.value = ''
      searchActive.value = false
    }
    void loadFiles(0)
    return
  }
  void selectFile(file)
}

async function selectFile(file: CloudFile) {
  selected.value = file
  renameDraft.value = file.name
  detail.value = null
  detailError.value = null
  detailLoading.value = true
  const request = ++detailRequest
  try {
    const response = await getFileDetail(file.id)
    if (request !== detailRequest || selected.value?.id !== file.id) return
    detail.value = response
  } catch (error) {
    if (request !== detailRequest) return
    const normalized = toDesktopError(error)
    detailError.value = normalized
    await handleAuthError(normalized)
  } finally {
    if (request === detailRequest) detailLoading.value = false
  }
}

function closeDetail() {
  detailRequest += 1
  selected.value = null
  detail.value = null
  detailLoading.value = false
  detailError.value = null
  downloadStartError.value = null
  renameDraft.value = ''
}

function toggleOrder() {
  ascending.value = !ascending.value
  reloadFirstPage()
}

function applyMutationResult(
  title: string,
  result: BatchMutationResult,
  names: Map<string, string>
) {
  if (!result.itemized) {
    mutationNotice.value = {
      title,
      succeeded: 0,
      failures: [],
      unverified: result.outcomes.length,
      note: '服务端未返回逐项结果，请刷新后自行核对，不能假定全部成功。'
    }
    return
  }
  const failures: MutationFailure[] = []
  let succeeded = 0
  for (const outcome of result.outcomes) {
    if (outcome.ok) succeeded += 1
    else {
      failures.push({
        name: names.get(outcome.id) ?? '项目',
        message: outcome.error?.message ?? '操作未成功'
      })
    }
  }
  mutationNotice.value = {
    title,
    succeeded,
    failures,
    unverified: 0,
    note: null
  }
}

function openNewFolderForm() {
  const gate = liveAccessError()
  if (gate) {
    filesError.value = gate
    return
  }
  newFolderOpen.value = true
  newFolderName.value = ''
  writeError.value = null
}

async function submitNewFolder() {
  if (writing.value) return
  const name = newFolderName.value.trim()
  if (!name) {
    writeError.value = { code: 'INVALID_NAME', message: '名称无效' }
    return
  }
  writing.value = true
  writeError.value = null
  try {
    await createFolder(folderId.value, name)
    newFolderOpen.value = false
    newFolderName.value = ''
    await loadFiles(0)
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

async function submitRename() {
  if (!selected.value || writing.value) return
  const name = renameDraft.value.trim()
  if (!name || name === selected.value.name) return
  writing.value = true
  writeError.value = null
  try {
    const updated = await renameFile(selected.value.id, name)
    selected.value = {
      ...selected.value,
      name: updated.name || name
    }
    files.value = files.value.map((file) =>
      file.id === selected.value?.id ? { ...file, name: updated.name || name } : file
    )
    renameDraft.value = selected.value.name
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

async function toggleStarFlow() {
  if (!selected.value || writing.value) return
  writing.value = true
  writeError.value = null
  const nextStarred = !selected.value.starred
  try {
    const updated = await setStar(selected.value.id, nextStarred)
    selected.value = { ...selected.value, starred: updated.starred }
    files.value = files.value.map((file) =>
      file.id === selected.value?.id ? { ...file, starred: updated.starred } : file
    )
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

function beginTransfer(mode: 'move' | 'copy') {
  if (selectedItems.value.length === 0 || searchActive.value) return
  const names = new Map(selectedItems.value.map((file) => [file.id, file.name]))
  pendingTransfer.value = {
    mode,
    ids: selectedItems.value.map((file) => file.id),
    names
  }
  writeError.value = null
  mutationNotice.value = null
}

function cancelTransfer() {
  pendingTransfer.value = null
}

async function commitTransferHere() {
  const pending = pendingTransfer.value
  if (!pending || writing.value) return
  writing.value = true
  writeError.value = null
  mutationNotice.value = null
  try {
    const result =
      pending.mode === 'move'
        ? await moveFiles(pending.ids, folderId.value)
        : await copyFiles(pending.ids, folderId.value, false)
    applyMutationResult(pending.mode === 'move' ? '移动' : '复制', result, pending.names)
    pendingTransfer.value = null
    selectedIds.value = new Set()
    await loadFiles(0)
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

function requestDeleteCurrent() {
  if (!selected.value || searchActive.value) return
  selectedIds.value = new Set([selected.value.id])
  requestDeleteSelected()
}

function requestDeleteSelected() {
  if (selectedItems.value.length === 0 || searchActive.value) return
  const ids = selectedItems.value.map((file) => file.id)
  const names = new Map(selectedItems.value.map((file) => [file.id, file.name]))
  const itemCount = ids.length
  askConfirm({
    title: '移入回收站',
    body: `确认将选中的 ${itemCount} 项移入回收站？可在回收站还原。`,
    confirmLabel: '移入回收站',
    danger: true,
    run: async () => {
      writing.value = true
      writeError.value = null
      mutationNotice.value = null
      try {
        const result = await deleteFiles(ids, folderId.value)
        applyMutationResult('删除', result, names)
        selectedIds.value = new Set()
        closeDetail()
        await loadFiles(0)
      } finally {
        writing.value = false
      }
    }
  })
}

async function enqueueLocalPaths(paths: string[]) {
  if (paths.length === 0) return
  const gate = liveAccessError()
  if (gate) {
    uploadStartError.value = gate
    return
  }
  if (searchActive.value) {
    uploadStartError.value = {
      code: 'INVALID_TARGET',
      message: '请先退出搜索，再上传到当前目录。'
    }
    return
  }
  uploadStartError.value = null
  uploadRunning.value = true
  try {
    const expanded = await expandUploadPaths(paths)
    if (expanded.files.length === 0) {
      batchNotice.value = {
        added: 0,
        failures: [],
        truncated: expanded.truncated,
        note:
          expanded.skipped > 0
            ? `未找到可上传的普通文件（已跳过 ${expanded.skipped} 项）。文件夹会递归展开，符号链接与隐藏文件会被跳过。`
            : '未找到可上传的普通文件。'
      }
      return
    }
    const outcomes = await enqueueUploads(
      folderId.value,
      expanded.files.map((file) => ({
        localPath: file.path,
        relativeDir: file.relativeDir,
        relativePath: file.relativePath
      }))
    )
    let added = 0
    const failures: BatchFailure[] = []
    for (const outcome of outcomes) {
      if (outcome.task) {
        mergeUploadView(outcome.task)
        added += 1
      } else {
        const name = outcome.path.split(/[/\\]/).pop() || outcome.path
        failures.push({
          name,
          message: outcome.error?.message || '加入上传队列失败'
        })
      }
    }
    const notes: string[] = []
    if (added > 0) {
      notes.push(`已加入 ${added} 个上传任务，可在「传输」查看进度。`)
    }
    if (expanded.folders.length > 0) {
      notes.push(
        `将保留目录结构：云端${expanded.folders.length > 0 ? `创建/复用 ${expanded.folders.length} 个子目录` : ''}。`
      )
    }
    if (expanded.truncated) {
      notes.push('文件较多，本次最多加入 100 个，其余请分批拖放。')
    }
    if (expanded.skipped > 0) {
      notes.push(`已跳过 ${expanded.skipped} 项（符号链接、隐藏文件或不可读）。`)
    }
    batchNotice.value = {
      added,
      failures,
      truncated: expanded.truncated,
      note: notes.length > 0 ? notes.join(' ') : null
    }
    if (added > 0) {
      // 秒传可能瞬间完成；短暂后刷新当前目录。
      window.setTimeout(() => {
        void loadFiles(offset.value)
      }, 1200)
    }
  } catch (error) {
    const normalized = toDesktopError(error)
    uploadStartError.value = normalized
    await handleAuthError(normalized)
  } finally {
    uploadRunning.value = false
  }
}

async function uploadLocalFiles() {
  const paths = await pickUploadFiles()
  if (!paths || paths.length === 0) return
  await enqueueLocalPaths(paths)
}

async function setupDragDropUpload() {
  dropUnlisten?.()
  dropUnlisten = null
  dropUnlisten = await getCurrentWebview().onDragDropEvent((event) => {
    const kind = event.payload.type
    if (kind === 'enter' || kind === 'over') {
      if (authenticated.value && !searchActive.value) {
        dropActive.value = true
      }
      return
    }
    if (kind === 'leave') {
      dropActive.value = false
      return
    }
    if (kind === 'drop') {
      dropActive.value = false
      if (!authenticated.value || searchActive.value || uploadRunning.value) {
        return
      }
      const paths = event.payload.paths.filter((item) => item.trim().length > 0)
      void enqueueLocalPaths(paths)
    }
  })
}

const checkedRowKeys = computed<DataTableRowKey[]>({
  get: () => Array.from(selectedIds.value),
  set: (keys) => {
    selectedIds.value = new Set(keys.map(String))
  }
})

const detailOpen = computed({
  get: () => selected.value !== null,
  set: (open: boolean) => {
    if (!open) closeDetail()
  }
})

const ITEM_ICON_PATHS: Record<'folder' | 'video' | 'file', string[]> = {
  folder: [
    'M3 7.5A1.5 1.5 0 0 1 4.5 6h4l2 2.5h7A1.5 1.5 0 0 1 19 10v7a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 3 17V7.5Z'
  ],
  video: [
    'M5.5 5.5h13A1.5 1.5 0 0 1 20 7v10a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17V7a1.5 1.5 0 0 1 1.5-1.5Z',
    'M10.2 9.6v4.8l4.3-2.4-4.3-2.4Z'
  ],
  file: [
    'M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z',
    'M13.5 3.5V8H18'
  ]
}

function itemIconNode(file: CloudFile) {
  const kind = file.isDirectory ? 'folder' : file.isVideo ? 'video' : 'file'
  return h(
    'svg',
    {
      viewBox: '0 0 24 24',
      fill: 'none',
      xmlns: 'http://www.w3.org/2000/svg',
      class: 'item-icon',
      'aria-hidden': 'true'
    },
    ITEM_ICON_PATHS[kind].map((d) =>
      h('path', {
        d,
        stroke: 'currentColor',
        'stroke-width': '1.7',
        'stroke-linecap': 'round',
        'stroke-linejoin': 'round'
      })
    )
  )
}

const fileColumns = computed<DataTableColumns<CloudFile>>(() => [
  { type: 'selection', width: 40, disabled: () => filesLoading.value },
  {
    title: '名称',
    key: 'name',
    ellipsis: { tooltip: true },
    render(file) {
      return h('span', { class: 'item-name-cell' }, [
        itemIconNode(file),
        h('span', { class: 'item-name' }, file.name),
        file.starred ? h('span', { class: 'star', title: '已星标' }, '★') : null
      ])
    }
  },
  {
    title: '类型',
    key: 'type',
    width: 88,
    render(file) {
      return h('span', { class: 'muted' }, typeLabel(file))
    }
  },
  {
    title: '大小',
    key: 'size',
    width: 100,
    align: 'right',
    render(file) {
      return formatSize(file)
    }
  },
  {
    title: '修改时间',
    key: 'modifiedAt',
    width: 160,
    render(file) {
      return h('span', { class: 'muted' }, formatDate(file.modifiedAt))
    }
  },
  {
    title: '操作',
    key: 'actions',
    width: 140,
    render(file) {
      if (file.isVideo && !file.isDirectory) {
        return h(
          NButton,
          {
            text: true,
            type: 'primary',
            disabled: playingFile.value !== null,
            onClick: (e: MouseEvent) => {
              e.stopPropagation()
              playingFile.value = file
            }
          },
          { default: () => '播放' }
        )
      }
      if (!file.isDirectory) return null
      return h(
        NButton,
        {
          text: true,
          type: 'primary',
          disabled: planningFolderId.value !== null || batchRunning.value,
          onClick: (e: MouseEvent) => {
            e.stopPropagation()
            void startFolderDownloadFlow(file)
          }
        },
        { default: () => (planningFolderId.value === file.id ? '分析中…' : '递归下载…') }
      )
    }
  }
])

function fileRowProps(file: CloudFile) {
  return {
    style: 'cursor: pointer',
    onClick: () => activateFile(file)
  }
}

function formatSize(file: CloudFile) {
  return file.isDirectory ? '—' : formatBytes(file.size)
}

function typeLabel(file: CloudFile) {
  if (file.isDirectory) return '文件夹'
  if (file.isVideo) return '视频'
  return file.suffix ? file.suffix.toUpperCase() : '文件'
}
</script>

<template>
  <main class="browser-view" :class="{ 'is-drop-target': dropActive }">
    <div v-if="dropActive" class="drop-overlay" aria-live="polite">
      松开以上传到当前目录（文件夹将递归展开为文件）
    </div>
    <section class="browser-header">
      <div>
        <p class="eyebrow">云端文件</p>
        <h2>{{ currentFolderName }}</h2>
      </div>
      <div class="browser-actions">
        <n-button secondary size="small" :disabled="!canGoUp || filesLoading" @click="goUp">
          上一级
        </n-button>
        <n-button secondary size="small" :disabled="filesLoading" @click="reloadFirstPage">
          刷新
        </n-button>
        <n-button
          type="primary"
          size="small"
          v-if="!searchActive"
          :disabled="writing || filesLoading || uploadRunning"
          @click="uploadLocalFiles"
        >
          {{ uploadRunning ? '加入上传…' : '上传文件' }}
        </n-button>
        <n-button
          type="primary"
          size="small"
          v-if="!searchActive"
          :disabled="writing || filesLoading"
          @click="openNewFolderForm"
        >
          新建文件夹
        </n-button>
      </div>
    </section>

    <n-breadcrumb aria-label="目录路径">
      <n-breadcrumb-item>
        <a href="#" @click.prevent="goRoot">全部文件</a>
      </n-breadcrumb-item>
      <n-breadcrumb-item v-if="searchActive">
        <span class="breadcrumb-current">搜索结果</span>
      </n-breadcrumb-item>
      <n-breadcrumb-item v-for="item in path" v-else :key="item.id">
        <a href="#" @click.prevent="goToPath(item)">{{ item.name }}</a>
      </n-breadcrumb-item>
    </n-breadcrumb>

    <section class="toolbar">
      <form class="search-form" @submit.prevent="submitSearch">
        <label class="search-label">
          <span>搜索</span>
          <n-input
            v-model:value="searchInput"
            type="text"
            clearable
            autocomplete="off"
            spellcheck="false"
            placeholder="按文件名搜索…"
            :disabled="filesLoading"
          />
        </label>
        <n-button secondary size="small" attr-type="submit" :disabled="filesLoading">
          搜索
        </n-button>
        <n-button
          secondary
          size="small"
          v-if="searchActive"
          :disabled="filesLoading"
          @click="clearSearch"
        >
          清除
        </n-button>
      </form>
      <n-checkbox
        v-model:checked="searchInCurrentFolder"
        class="search-scope"
        :disabled="filesLoading"
        @update:checked="() => searchActive && reloadFirstPage()"
      >
        仅当前目录
      </n-checkbox>
      <label v-if="!searchActive">
        <span>排序</span>
        <n-select
          v-model:value="order"
          :options="orderOptions"
          size="small"
          style="width: 120px"
          @update:value="reloadFirstPage"
        />
      </label>
      <n-button secondary size="small" v-if="!searchActive" @click="toggleOrder">
        {{ ascending ? '升序 ↑' : '降序 ↓' }}
      </n-button>
      <label>
        <span>筛选</span>
        <n-select
          v-model:value="filter"
          :options="filterOptions"
          size="small"
          style="width: 100px"
          @update:value="reloadFirstPage"
        />
      </label>
      <label>
        <span>每页</span>
        <n-select
          v-model:value="pageSize"
          :options="pageSizeOptions"
          size="small"
          style="width: 80px"
          @update:value="reloadFirstPage"
        />
      </label>
      <span class="count-label">{{ rangeLabel }}</span>
    </section>

    <section v-if="newFolderOpen" class="inline-form-bar" aria-label="新建文件夹">
      <label>
        <span>文件夹名称</span>
        <n-input
          v-model:value="newFolderName"
          maxlength="255"
          autocomplete="off"
          spellcheck="false"
          :disabled="writing"
          @keydown.enter.prevent="submitNewFolder"
        />
      </label>
      <n-button type="primary" size="small" :disabled="writing" @click="submitNewFolder">
        {{ writing ? '创建中…' : '创建' }}
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="newFolderOpen = false">
        取消
      </n-button>
    </section>

    <section v-if="pendingTransfer" class="batch-bar batch-bar--transfer" aria-label="选择目标目录">
      <span
        >正在{{ pendingTransfer.mode === 'move' ? '移动' : '复制' }}
        <strong>{{ pendingTransfer.ids.length }}</strong> 项。导航到目标目录后点「放到这里」。</span
      >
      <n-button
        type="primary"
        size="small"
        :disabled="writing || searchActive"
        @click="commitTransferHere"
      >
        {{ writing ? '处理中…' : '放到这里' }}
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="cancelTransfer"> 取消 </n-button>
    </section>

    <section
      v-if="selectedItems.length && !pendingTransfer"
      class="batch-bar"
      aria-label="批量操作"
    >
      <span
        >已选 <strong>{{ selectedItems.length }}</strong> 项<template
          v-if="downloadableSelected.length"
          >（其中 {{ downloadableSelected.length }} 个文件可下载）</template
        ></span
      >
      <n-button
        type="primary"
        size="small"
        v-if="downloadableSelected.length"
        :disabled="batchRunning || planningFolderId !== null || writing"
        @click="startBatchDownloadFlow"
      >
        {{ batchRunning ? '正在加入…' : '下载所选到…' }}
      </n-button>
      <n-button
        secondary
        size="small"
        v-if="!searchActive"
        :disabled="writing"
        @click="beginTransfer('move')"
      >
        移动…
      </n-button>
      <n-button
        secondary
        size="small"
        v-if="!searchActive"
        :disabled="writing"
        @click="beginTransfer('copy')"
      >
        复制…
      </n-button>
      <n-button
        secondary
        size="small"
        v-if="!searchActive"
        :disabled="writing"
        @click="requestDeleteSelected"
      >
        删除…
      </n-button>
      <n-button
        secondary
        size="small"
        :disabled="batchRunning || writing"
        @click="clearFileSelection"
      >
        取消选择
      </n-button>
    </section>

    <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
    <p v-if="filesError" class="error-banner">
      {{ filesError.message }}
      <n-button text type="primary" @click="reloadFirstPage">重试</n-button>
    </p>
    <p v-if="uploadStartError" class="error-banner">{{ uploadStartError.message }}</p>

    <section class="panel file-panel">
      <n-spin :show="filesLoading">
        <n-data-table
          v-if="files.length"
          :columns="fileColumns"
          :data="files"
          :row-key="(row: CloudFile) => row.id"
          :row-props="fileRowProps"
          v-model:checked-row-keys="checkedRowKeys"
          :bordered="false"
          :single-line="false"
          size="small"
          :pagination="false"
        />
        <div v-else-if="filesLoading" class="spin-placeholder" />
        <n-empty v-else class="panel-empty">
          <template #default>
            <strong>{{
              !authenticated ? '未登录' : searchActive ? '没有匹配结果' : '此目录为空'
            }}</strong>
            <p class="muted empty-desc">
              {{
                !authenticated
                  ? '登录后可查看云盘文件。'
                  : searchActive
                    ? '试试其他关键词，或切换「仅当前目录」。'
                    : '没有文件或子文件夹。'
              }}
            </p>
          </template>
        </n-empty>
      </n-spin>

      <footer class="pager">
        <n-button
          secondary
          size="small"
          :disabled="offset === 0 || filesLoading"
          @click="loadFiles(Math.max(0, offset - pageSize))"
        >
          上一页
        </n-button>
        <span class="muted">{{ rangeLabel }}</span>
        <n-button
          secondary
          size="small"
          :disabled="!hasMore || filesLoading"
          @click="loadFiles(offset + pageSize)"
        >
          下一页
        </n-button>
      </footer>
    </section>

    <n-drawer v-model:show="detailOpen" :width="340" placement="right">
      <n-drawer-content closable :title="selected?.name || '文件详情'">
        <template v-if="selected">
          <p class="eyebrow">文件详情</p>
          <dl class="detail-list">
            <div>
              <dt>类型</dt>
              <dd>{{ typeLabel(selected) }}</dd>
            </div>
            <div>
              <dt>大小</dt>
              <dd>{{ formatSize(selected) }}</dd>
            </div>
            <div>
              <dt>修改时间</dt>
              <dd>{{ formatDate(selected.modifiedAt) }}</dd>
            </div>
            <div>
              <dt>星标</dt>
              <dd>{{ selected.starred ? '已星标' : '未星标' }}</dd>
            </div>
          </dl>
          <p v-if="detailLoading" class="hint">正在核对官方详情…</p>
          <p v-else-if="detailError" class="error-banner">{{ detailError.message }}</p>
          <p v-else-if="detail" class="hint">官方详情接口已返回该文件。</p>
          <form class="inline-form" @submit.prevent="submitRename">
            <label>
              <span>重命名</span>
              <n-input
                v-model:value="renameDraft"
                maxlength="255"
                autocomplete="off"
                spellcheck="false"
                :disabled="writing || searchActive"
              />
            </label>
            <n-button
              secondary
              size="small"
              attr-type="submit"
              :disabled="writing || searchActive || renameDraft.trim() === selected.name"
            >
              保存名称
            </n-button>
          </form>
          <div class="detail-actions">
            <n-button
              secondary
              size="small"
              :disabled="writing || searchActive"
              @click="toggleStarFlow"
            >
              {{ selected.starred ? '取消星标' : '加星标' }}
            </n-button>
            <n-button
              secondary
              size="small"
              v-if="!selected.isDirectory"
              :disabled="savingPath"
              @click="startDownloadFlow(selected)"
            >
              {{ savingPath ? '选择保存位置…' : '下载到…' }}
            </n-button>
            <n-button
              secondary
              size="small"
              v-if="!searchActive"
              :disabled="writing"
              @click="requestDeleteCurrent"
            >
              删除…
            </n-button>
          </div>
          <p v-if="downloadStartError" class="error-banner">
            {{ downloadStartError.message }}
          </p>
        </template>
      </n-drawer-content>
    </n-drawer>

    <section v-if="mutationNotice" class="panel batch-panel" aria-label="写操作结果">
      <header class="download-head">
        <p class="eyebrow">{{ mutationNotice.title }}结果</p>
        <n-button text type="primary" @click="closeMutationNotice">关闭</n-button>
      </header>
      <p class="muted batch-summary">
        成功 {{ mutationNotice.succeeded }} 项<template v-if="mutationNotice.failures.length"
          >，失败 {{ mutationNotice.failures.length }} 项</template
        ><template v-if="mutationNotice.unverified"
          >，待核对 {{ mutationNotice.unverified }} 项</template
        >。
      </p>
      <p v-if="mutationNotice.note" class="hint">{{ mutationNotice.note }}</p>
      <ul v-if="mutationNotice.failures.length" class="batch-failure-list">
        <li v-for="(failure, index) in mutationNotice.failures" :key="`${failure.name}-${index}`">
          <span class="batch-failure-name">{{ failure.name }}</span>
          <span class="muted">{{ failure.message }}</span>
        </li>
      </ul>
    </section>

    <section v-if="batchNotice || batchError" class="panel batch-panel" aria-label="批量下载结果">
      <header class="download-head">
        <p class="eyebrow">批量下载</p>
        <n-button text type="primary" @click="closeBatchNotice">关闭</n-button>
      </header>
      <p v-if="batchError" class="error-banner">{{ batchError.message }}</p>
      <template v-if="batchNotice">
        <p class="muted batch-summary">
          已加入 {{ batchNotice.added }} 个下载任务<template v-if="batchNotice.failures.length"
            >，{{ batchNotice.failures.length }} 个未加入</template
          >。
        </p>
        <p v-if="batchNotice.note" class="muted">{{ batchNotice.note }}</p>
        <p v-if="batchNotice.truncated" class="hint">
          文件夹内文件超过 500 个，本次仅加入前 500 个。
        </p>
        <ul v-if="batchNotice.failures.length" class="batch-failure-list">
          <li v-for="(failure, index) in batchNotice.failures" :key="`${failure.name}-${index}`">
            <span class="batch-failure-name">{{ failure.name }}</span>
            <span class="muted">{{ failure.message }}</span>
          </li>
        </ul>
      </template>
    </section>

    <VideoPlayerModal
      v-if="playingFile"
      :file-id="playingFile.id"
      :file-name="playingFile.name"
      @close="playingFile = null"
    />
  </main>
</template>
