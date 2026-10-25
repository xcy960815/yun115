<script setup lang="ts">
import {
  NButton,
  NCheckbox,
  NDrawer,
  NDrawerContent,
  NDropdown,
  NEmpty,
  NInput,
  NSelect,
  NSpin,
  type DropdownDividerOption,
  type DropdownOption
} from 'naive-ui'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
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

const route = useRoute()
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

const ctxMenuShow = ref(false)
const ctxMenuX = ref(0)
const ctxMenuY = ref(0)
const ctxTarget = ref<CloudFile | null>(null)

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
const bottomSummary = computed(() => {
  if (selectedItems.value.length > 0) {
    const downloadable = downloadableSelected.value.length
    return downloadable > 0
      ? `已选 ${selectedItems.value.length} 项 · 其中 ${downloadable} 个可下载`
      : `已选 ${selectedItems.value.length} 项`
  }
  return rangeLabel.value
})

function applyFolderQuery() {
  const raw = route.query.folderId
  const value = Array.isArray(raw) ? raw[0] : raw
  if (typeof value !== 'string' || !value.trim()) return false
  const next = value.trim()
  if (!/^\d+$/.test(next)) return false
  if (folderId.value !== next) folderId.value = next
  if (searchActive.value) {
    searchInput.value = ''
    searchKeyword.value = ''
    searchActive.value = false
  }
  return true
}

function isEditableKeyboardTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  const tag = target.tagName
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true
  if (target.isContentEditable) return true
  return target.closest('input, textarea, select, [contenteditable="true"]') !== null
}

function onFilesPageKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.defaultPrevented) return
  if (isEditableKeyboardTarget(event.target)) return

  const meta = event.metaKey || event.ctrlKey
  const key = event.key

  if (key === 'F5' || (meta && (key === 'r' || key === 'R'))) {
    event.preventDefault()
    reloadFirstPage()
    return
  }

  if (meta && (key === 'a' || key === 'A')) {
    event.preventDefault()
    selectAllPage()
    return
  }

  if (key === 'Delete' || key === 'Backspace') {
    if (writing.value || searchActive.value || selectedItems.value.length === 0) return
    event.preventDefault()
    requestDeleteSelected()
  }
}

onMounted(() => {
  applyFolderQuery()
  if (authenticated.value) void loadFiles(0)
  void setupDragDropUpload()
  window.addEventListener('keydown', onFilesPageKeydown)
})

onUnmounted(() => {
  window.removeEventListener('keydown', onFilesPageKeydown)
  dropUnlisten?.()
  dropUnlisten = null
  dropActive.value = false
})

watch(authenticated, (value) => {
  if (value) {
    applyFolderQuery()
    void loadFiles(0)
  }
})
watch(
  () => route.query.folderId,
  () => {
    if (!applyFolderQuery()) return
    if (authenticated.value) void loadFiles(0)
  }
)

function clearFileSelection() {
  selectedIds.value = new Set()
}

function rowChecked(file: CloudFile) {
  return selectedIds.value.has(file.id)
}

function toggleSelected(file: CloudFile) {
  const next = new Set(selectedIds.value)
  if (next.has(file.id)) next.delete(file.id)
  else next.add(file.id)
  selectedIds.value = next
}

function selectAllPage() {
  selectedIds.value = new Set(files.value.map((file) => file.id))
}

function invertSelection() {
  const next = new Set<string>()
  for (const file of files.value) {
    if (!selectedIds.value.has(file.id)) next.add(file.id)
  }
  selectedIds.value = next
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

const detailOpen = computed({
  get: () => selected.value !== null,
  set: (open: boolean) => {
    if (!open) closeDetail()
  }
})

function openCtxMenu(event: MouseEvent) {
  ctxMenuX.value = event.clientX
  ctxMenuY.value = event.clientY
  ctxMenuShow.value = true
}

function onRowContextMenu(event: MouseEvent, file: CloudFile) {
  event.preventDefault()
  event.stopPropagation()
  if (!selectedIds.value.has(file.id)) {
    selectedIds.value = new Set([file.id])
  }
  ctxTarget.value = file
  openCtxMenu(event)
}

function onEmptyContextMenu(event: MouseEvent) {
  event.preventDefault()
  ctxTarget.value = null
  openCtxMenu(event)
}

function gateLiveOp(): boolean {
  const gate = liveAccessError()
  if (gate) {
    filesError.value = gate
    return false
  }
  return true
}

const ctxMenuOptions = computed((): Array<DropdownOption | DropdownDividerOption> => {
  const liveBlocked = liveAccessError() !== null
  const busy = writing.value || filesLoading.value
  const items = selectedItems.value
  const multi = items.length > 1
  const single = items.length === 1 ? items[0] : null
  const inSearch = searchActive.value

  if (!ctxTarget.value) {
    return [
      { label: '刷新', key: 'refresh', disabled: busy },
      { type: 'divider', key: 'd-empty' },
      {
        label: uploadRunning.value ? '加入上传…' : '上传文件',
        key: 'upload',
        disabled: busy || uploadRunning.value || liveBlocked || inSearch
      },
      {
        label: '新建文件夹',
        key: 'new-folder',
        disabled: busy || liveBlocked || inSearch
      }
    ]
  }

  const options: Array<DropdownOption | DropdownDividerOption> = []

  if (single?.isDirectory) {
    options.push({ label: '打开文件夹', key: 'open', disabled: busy })
  } else if (single && !single.isDirectory) {
    options.push({ label: '查看详情', key: 'detail', disabled: busy })
  }

  if (single?.isDirectory) {
    options.push({
      label: planningFolderId.value === single.id ? '分析中…' : '递归下载',
      key: 'download-folder',
      disabled: busy || liveBlocked || planningFolderId.value !== null || batchRunning.value
    })
  } else if (single && !single.isDirectory) {
    options.push({
      label: savingPath.value ? '选择保存位置…' : '下载到…',
      key: 'download',
      disabled: busy || liveBlocked || savingPath.value
    })
  } else if (multi && downloadableSelected.value.length > 0) {
    options.push({
      label: batchRunning.value ? '正在加入…' : '下载所选…',
      key: 'download-selected',
      disabled: busy || liveBlocked || batchRunning.value || planningFolderId.value !== null
    })
  }

  if (single) {
    options.push({ type: 'divider', key: 'd-single' })
    options.push({
      label: '重命名',
      key: 'rename',
      disabled: busy || liveBlocked || inSearch
    })
    options.push({
      label: single.starred ? '取消星标' : '加星标',
      key: 'star',
      disabled: busy || liveBlocked || inSearch
    })
  }

  if (items.length > 0) {
    options.push({ type: 'divider', key: 'd-batch' })
    options.push({
      label: '移动…',
      key: 'move',
      disabled: busy || liveBlocked || inSearch
    })
    options.push({
      label: '复制…',
      key: 'copy',
      disabled: busy || liveBlocked || inSearch
    })
    options.push({
      label: '删除…',
      key: 'delete',
      disabled: busy || liveBlocked || inSearch
    })
  }

  return options
})

function onCtxMenuShowUpdate(show: boolean) {
  ctxMenuShow.value = show
}

function onCtxMenuSelect(key: string | number) {
  ctxMenuShow.value = false
  const action = String(key)
  const single = selectedItems.value.length === 1 ? selectedItems.value[0] : null

  switch (action) {
    case 'open': {
      const file = single ?? ctxTarget.value
      if (file?.isDirectory) activateFile(file)
      break
    }
    case 'detail': {
      const file = single ?? ctxTarget.value
      if (file && !file.isDirectory) void selectFile(file)
      break
    }
    case 'download': {
      if (!gateLiveOp()) return
      if (single && !single.isDirectory) void startDownloadFlow(single)
      break
    }
    case 'download-folder': {
      if (!gateLiveOp()) return
      if (single?.isDirectory) void startFolderDownloadFlow(single)
      break
    }
    case 'download-selected': {
      if (!gateLiveOp()) return
      void startBatchDownloadFlow()
      break
    }
    case 'rename': {
      if (!gateLiveOp()) return
      if (single) void selectFile(single)
      break
    }
    case 'star': {
      if (!gateLiveOp()) return
      if (!single || writing.value) return
      selected.value = single
      renameDraft.value = single.name
      void toggleStarFlow()
      break
    }
    case 'move': {
      if (!gateLiveOp()) return
      beginTransfer('move')
      break
    }
    case 'copy': {
      if (!gateLiveOp()) return
      beginTransfer('copy')
      break
    }
    case 'delete': {
      if (!gateLiveOp()) return
      requestDeleteSelected()
      break
    }
    case 'refresh':
      reloadFirstPage()
      break
    case 'upload': {
      if (!gateLiveOp()) return
      void uploadLocalFiles()
      break
    }
    case 'new-folder':
      openNewFolderForm()
      break
    default:
      break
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
  <main class="files-page" :class="{ 'is-drop-target': dropActive }">
    <div v-if="dropActive" class="drop-overlay" aria-live="polite">
      松开以上传到当前目录（文件夹将递归展开为文件）
    </div>

    <header class="files-title-row">
      <h1>{{ currentFolderName }}</h1>
    </header>

    <section class="files-actions" aria-label="文件操作">
      <button
        type="button"
        class="files-action"
        :disabled="writing || filesLoading || uploadRunning"
        @click="uploadLocalFiles"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M12 16V5m0 0-4 4m4-4 4 4M5 19h14"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        {{ uploadRunning ? '加入上传…' : '上传文件' }}
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || filesLoading"
        @click="openNewFolderForm"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M3 7.2A1.7 1.7 0 0 1 4.7 5.5h4l2 2.2h8.6A1.7 1.7 0 0 1 21 9.4v8a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 17.4V7.2Z"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linejoin="round"
          />
          <path
            d="M12 11v5m-2.5-2.5h5"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
          />
        </svg>
        新建文件夹
      </button>

      <span class="files-action-divider" />

      <button
        type="button"
        class="files-action"
        :disabled="
          batchRunning || planningFolderId !== null || writing || downloadableSelected.length === 0
        "
        @click="startBatchDownloadFlow"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M12 5v11m0 0 4-4m-4 4-4-4M5 19h14"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        {{ batchRunning ? '正在加入…' : '下载所选…' }}
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || selectedItems.length === 0 || searchActive"
        @click="beginTransfer('move')"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="m9 5-4 4 4 4M5 9h10m-4 6 4 4 4-4m-4 4V9"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        移动…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || selectedItems.length === 0 || searchActive"
        @click="beginTransfer('copy')"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <rect
            x="8.5"
            y="8.5"
            width="11"
            height="11"
            rx="1.6"
            stroke="currentColor"
            stroke-width="1.7"
          />
          <path
            d="M15.5 5.5v-.4A1.6 1.6 0 0 0 13.9 3.5H5.6A1.6 1.6 0 0 0 4 5.1v8.3a1.6 1.6 0 0 0 1.6 1.6h.4"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
          />
        </svg>
        复制…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || selectedItems.length === 0 || searchActive"
        @click="requestDeleteSelected"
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
        删除…
      </button>
    </section>

    <div class="files-crumbs-row">
      <div class="files-crumbs">
        <button type="button" class="files-crumbs-root" title="全部文件" @click="goRoot">
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M4 10.5 12 4l8 6.5V20a1 1 0 0 1-1 1h-5v-6H10v6H5a1 1 0 0 1-1-1v-9.5Z"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linejoin="round"
            />
          </svg>
        </button>
        <template v-if="!searchActive">
          <template v-for="(item, index) in path" :key="item.id">
            <span v-if="index > 0" class="files-crumb-sep">/</span>
            <a
              v-if="index < path.length - 1"
              class="files-crumb-link"
              href="#"
              @click.prevent="goToPath(item)"
              >{{ item.name }}</a
            >
            <span v-else class="files-crumb-current">{{ item.name }}</span>
          </template>
        </template>
        <span v-else class="files-crumb-current">搜索结果</span>
      </div>
      <div class="files-action-search">
        <n-checkbox
          v-model:checked="searchInCurrentFolder"
          :disabled="filesLoading"
          @update:checked="() => searchActive && reloadFirstPage()"
        >
          仅当前目录
        </n-checkbox>
        <n-input
          v-model:value="searchInput"
          size="small"
          clearable
          autocomplete="off"
          spellcheck="false"
          placeholder="搜索文件…"
          :disabled="filesLoading"
          @keydown.enter.prevent="submitSearch"
        />
        <n-button
          v-if="searchActive"
          text
          type="primary"
          :disabled="filesLoading"
          @click="clearSearch"
        >
          清除
        </n-button>
      </div>
      <div class="files-crumbs-tools">
        <n-select
          v-if="!searchActive"
          v-model:value="order"
          :options="orderOptions"
          size="small"
          style="width: 104px"
          @update:value="reloadFirstPage"
        />
        <button
          v-if="!searchActive"
          type="button"
          class="files-tool-btn is-icon"
          :title="ascending ? '当前升序，点击切换为降序' : '当前降序，点击切换为升序'"
          @click="toggleOrder"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M8 5v14m0 0-3-3m3 3 3-3M16 19V5m0 0-3 3m3-3 3 3"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
        <n-select
          v-model:value="filter"
          :options="filterOptions"
          size="small"
          style="width: 92px"
          @update:value="reloadFirstPage"
        />
        <button
          type="button"
          class="files-tool-btn is-icon"
          :disabled="!canGoUp || filesLoading"
          title="上一级"
          @click="goUp"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="m14 6-6 6 6 6"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
      </div>
    </div>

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

    <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
    <p v-if="filesError" class="error-banner">
      {{ filesError.message }}
      <n-button text type="primary" @click="reloadFirstPage">重试</n-button>
    </p>
    <p v-if="uploadStartError" class="error-banner">{{ uploadStartError.message }}</p>

    <section class="files-table-wrap">
      <button
        type="button"
        class="files-fab"
        :disabled="filesLoading"
        title="刷新"
        @click="reloadFirstPage"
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

      <n-spin :show="filesLoading">
        <div v-if="files.length" class="files-table-scroll" @contextmenu="onEmptyContextMenu">
          <table class="files-table">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th class="files-cell-center" style="width: 110px">大小</th>
                <th class="files-cell-center" style="width: 92px">类型</th>
                <th class="files-cell-center" style="width: 150px">修改时间</th>
                <th style="width: 96px">操作</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="file in files"
                :key="file.id"
                :class="{ 'is-selected': rowChecked(file) }"
                @click="activateFile(file)"
                @contextmenu="onRowContextMenu($event, file)"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(file)"
                    :disabled="filesLoading"
                    @update:checked="() => toggleSelected(file)"
                  />
                </td>
                <td>
                  <span class="files-name-cell">
                    <svg
                      v-if="file.isDirectory"
                      class="files-folder-icon"
                      viewBox="0 0 24 24"
                      aria-hidden="true"
                    >
                      <path
                        d="M3 6.9c0-.9.7-1.6 1.6-1.6h4.2c.5 0 1 .23 1.3.63l1 1.27h8.3c.9 0 1.6.7 1.6 1.6v1.3H3V6.9Z"
                        fill="#f0a53a"
                      />
                      <path
                        d="M3 9.8h18v7.6c0 .9-.7 1.6-1.6 1.6H4.6c-.9 0-1.6-.7-1.6-1.6V9.8Z"
                        fill="#ffcd4d"
                      />
                    </svg>
                    <svg
                      v-else-if="file.isVideo"
                      class="files-file-icon"
                      viewBox="0 0 24 24"
                      fill="none"
                      aria-hidden="true"
                    >
                      <path
                        d="M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linejoin="round"
                      />
                      <path d="M13.5 3.5V8H18" stroke="currentColor" stroke-width="1.6" />
                      <path d="M10.2 10.6v4.8l4.3-2.4-4.3-2.4Z" fill="currentColor" />
                    </svg>
                    <svg
                      v-else
                      class="files-file-icon"
                      viewBox="0 0 24 24"
                      fill="none"
                      aria-hidden="true"
                    >
                      <path
                        d="M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linejoin="round"
                      />
                      <path d="M13.5 3.5V8H18" stroke="currentColor" stroke-width="1.6" />
                    </svg>
                    <span class="item-name" :title="file.name">{{ file.name }}</span>
                    <span v-if="file.starred" class="files-star" title="已星标">★</span>
                  </span>
                </td>
                <td class="files-cell-center files-cell-num">{{ formatSize(file) }}</td>
                <td class="files-cell-center files-cell-muted">{{ typeLabel(file) }}</td>
                <td class="files-cell-center files-cell-muted files-cell-num">
                  {{ formatDate(file.modifiedAt) }}
                </td>
                <td>
                  <n-button
                    v-if="file.isVideo && !file.isDirectory"
                    text
                    type="primary"
                    size="tiny"
                    :disabled="playingFile !== null"
                    @click.stop="playingFile = file"
                  >
                    播放
                  </n-button>
                  <n-button
                    v-else-if="file.isDirectory"
                    text
                    type="primary"
                    size="tiny"
                    :disabled="planningFolderId !== null || batchRunning"
                    @click.stop="startFolderDownloadFlow(file)"
                  >
                    {{ planningFolderId === file.id ? '分析中…' : '递归下载' }}
                  </n-button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else-if="filesLoading" class="spin-placeholder" />
        <n-empty v-else class="panel-empty" @contextmenu="onEmptyContextMenu">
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

      <footer class="files-bottom-bar">
        <button
          type="button"
          class="files-link-btn"
          :disabled="filesLoading || files.length === 0"
          @click="selectAllPage"
        >
          全选
        </button>
        <button
          type="button"
          class="files-link-btn"
          :disabled="filesLoading || files.length === 0"
          @click="invertSelection"
        >
          反选
        </button>
        <span class="files-count">{{ bottomSummary }}</span>
        <button
          v-if="selectedItems.length > 0"
          type="button"
          class="files-link-btn"
          :disabled="filesLoading"
          @click="clearFileSelection"
        >
          清除
        </button>
        <div class="files-bottom-right">
          <button
            type="button"
            class="page-step"
            :disabled="offset === 0 || filesLoading"
            title="上一页"
            @click="loadFiles(Math.max(0, offset - pageSize))"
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
            :disabled="!hasMore || filesLoading"
            title="下一页"
            @click="loadFiles(offset + pageSize)"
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
          <span class="files-page-size">
            每页显示
            <n-select
              v-model:value="pageSize"
              :options="pageSizeOptions"
              size="small"
              style="width: 78px"
              @update:value="reloadFirstPage"
            />
          </span>
        </div>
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

    <VideoPlayerModal
      v-if="playingFile"
      :file-id="playingFile.id"
      :file-name="playingFile.name"
      @close="playingFile = null"
    />
  </main>
</template>
