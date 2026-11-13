import type { DropdownDividerOption, DropdownOption } from 'naive-ui'
import { onBeforeUnmount, computed, h, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import {
  analyzeDownloadSpeed,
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
  type CloudFile,
  type CloudPath,
  type DesktopError,
  type DownloadSpeedInfo,
  type FileDetail,
  type FileFilter,
  type FileOrder
} from '../api'
import { dialog, message } from '../ui/naive'
import { useConfirm } from './useConfirm'
import { useContextMenu } from './useContextMenu'
import { useDownloads } from './useDownloads'
import { useUploads } from './useUploads'
import { useSession } from './useSession'
import { useMutationNotice } from './useMutationNotice'
import { useRowSelection } from './useRowSelection'
import { formatBytes, formatDate } from '../utils/format'
import { isEditableKeyboardTarget } from '../utils/keyboard'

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
type PendingTransfer = {
  mode: 'move' | 'copy'
  ids: string[]
  names: Map<string, string>
}

export function useFilesPage() {
  const route = useRoute()
  const { authenticated, currentAccountId, liveAccessError, handleAuthError } = useSession()
  const pageAccountId = currentAccountId.value
  let disposed = false
  function accountIsCurrent() {
    return (
      !disposed && !!pageAccountId && pageAccountId === currentAccountId.value && !liveAccessError()
    )
  }
  onBeforeUnmount(() => {
    disposed = true
  })
  const { downloadStartError, savingPath, mergeDownloadView } = useDownloads()
  const { uploadStartError, mergeUploadView } = useUploads()
  const { askConfirm } = useConfirm()
  const { writeError, mutationNotice, closeMutationNotice, applyMutationResult } =
    useMutationNotice()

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
  const analyzingSpeed = ref(false)
  let detailRequest = 0

  const playingFile = ref<CloudFile | null>(null)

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
  const pendingTransfer = ref<PendingTransfer | null>(null)
  const renameDraft = ref('')

  const {
    ctxMenuShow,
    ctxMenuX,
    ctxMenuY,
    ctxTarget,
    closeCtxMenu,
    onCtxMenuShowUpdate,
    onEmptyContextMenu,
    onRowContextMenu: openRowCtxMenu
  } = useContextMenu<CloudFile>()

  const {
    selectedIds,
    selectedItems,
    rowChecked,
    toggleSelected,
    selectAllPage,
    invertSelection,
    clearSelection: clearFileSelection,
    selectOnly,
    isSelected
  } = useRowSelection(files, (file) => file.id)
  const downloadableSelected = computed(() =>
    selectedItems.value.filter((file) => !file.isDirectory)
  )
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

  function closeBatchNotice() {
    batchNotice.value = null
    batchError.value = null
  }

  function applyBatchOutcomes(outcomes: BatchDownloadOutcome[]) {
    let added = 0
    const failures: BatchFailure[] = []
    for (const outcome of outcomes) {
      if (outcome.task) {
        mergeDownloadView(outcome.task, pageAccountId)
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
    if (!pageAccountId || !accountIsCurrent()) return
    if (batchRunning.value || planningFolderId.value || downloadableSelected.value.length === 0) {
      return
    }
    const filesToDownload = downloadableSelected.value
    batchRunning.value = true
    batchError.value = null
    batchNotice.value = null
    try {
      const directory = await pickDownloadDirectory()
      if (!directory || !accountIsCurrent()) return
      const outcomes = await startBatchDownload(
        directory,
        filesToDownload.map((file) => ({
          fileId: file.id,
          relativePath: file.name
        })),
        pageAccountId
      )
      const result = applyBatchOutcomes(outcomes)
      batchNotice.value = {
        added: result.added,
        failures: result.failures,
        truncated: false,
        note: null
      }
      clearFileSelection()
    } catch (error) {
      const normalized = toDesktopError(error)
      batchError.value = normalized
      await handleAuthError(normalized)
    } finally {
      batchRunning.value = false
    }
  }

  async function startFolderDownloadFlow(folder: CloudFile) {
    if (!pageAccountId || !accountIsCurrent()) return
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
      if (!directory || !accountIsCurrent()) return
      const outcomes = await startBatchDownload(
        directory,
        plan.files.map((file) => ({
          fileId: file.fileId,
          relativePath: file.relativePath
        })),
        pageAccountId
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
    if (!pageAccountId || !accountIsCurrent()) return
    if (savingPath.value) return
    savingPath.value = true
    downloadStartError.value = null
    try {
      const destination = await pickSaveDestination(file.name)
      if (!destination || !accountIsCurrent()) return
      mergeDownloadView(await startDownload(file.id, destination, pageAccountId), pageAccountId)
    } catch (error) {
      if (accountIsCurrent()) downloadStartError.value = toDesktopError(error)
    } finally {
      if (accountIsCurrent()) savingPath.value = false
    }
  }

  async function loadFiles(nextOffset: number) {
    if (!pageAccountId || !accountIsCurrent()) return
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
      clearFileSelection()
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

  /** 对齐参考：≥1 MiB/s 用 MB/s（两位），否则 KB/s。 */
  function formatDownloadSpeed(bytesPerSecond: number): string {
    if (bytesPerSecond >= 1_048_576) {
      return `${Math.round((bytesPerSecond / 1_048_576) * 100) / 100} MB/s`
    }
    return `${Math.round((bytesPerSecond / 1024) * 100) / 100} KB/s`
  }

  function showSpeedAnalysis(info: DownloadSpeedInfo) {
    dialog.info({
      title: '下载链接速度分析',
      content: () =>
        h('div', { class: 'speed-analysis-body' }, [
          h('p', `单线程速度：${formatDownloadSpeed(info.singleSpeed)}`),
          h('p', `总速度限制：${formatDownloadSpeed(info.totalSpeed)}`),
          h('p', `总线程数：${info.totalThreads}`)
        ]),
      positiveText: '我知道了'
    })
  }

  async function analyzeSpeedFlow() {
    const file = selected.value
    if (!file || file.isDirectory || analyzingSpeed.value || writing.value) return
    const gate = liveAccessError()
    if (gate) {
      message.error(gate.message)
      return
    }
    analyzingSpeed.value = true
    try {
      const info = await analyzeDownloadSpeed(file.id)
      showSpeedAnalysis(info)
    } catch (error) {
      const normalized = toDesktopError(error)
      message.error(normalized.message)
      await handleAuthError(normalized)
    } finally {
      analyzingSpeed.value = false
    }
  }

  function closeDetail() {
    detailRequest += 1
    selected.value = null
    detail.value = null
    detailLoading.value = false
    detailError.value = null
    downloadStartError.value = null
    analyzingSpeed.value = false
    renameDraft.value = ''
  }

  function toggleOrder() {
    ascending.value = !ascending.value
    reloadFirstPage()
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
    if (!pageAccountId || !accountIsCurrent()) return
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
    if (!pageAccountId || !accountIsCurrent()) return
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
    if (!pageAccountId || !accountIsCurrent()) return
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
    if (!pageAccountId || !accountIsCurrent()) return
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
      clearFileSelection()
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
          clearFileSelection()
          closeDetail()
          await loadFiles(0)
        } finally {
          writing.value = false
        }
      }
    })
  }

  async function enqueueLocalPaths(paths: string[]) {
    if (!pageAccountId || !accountIsCurrent()) return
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
      if (!pageAccountId || !accountIsCurrent()) return
      const outcomes = await enqueueUploads(
        folderId.value,
        expanded.files.map((file) => ({
          localPath: file.path,
          relativeDir: file.relativeDir,
          relativePath: file.relativePath
        })),
        pageAccountId
      )
      let added = 0
      const failures: BatchFailure[] = []
      for (const outcome of outcomes) {
        if (outcome.task) {
          mergeUploadView(outcome.task, pageAccountId)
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
      if (accountIsCurrent()) uploadStartError.value = normalized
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
    const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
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
    if (disposed) unlisten()
    else dropUnlisten = unlisten
  }

  const detailOpen = computed({
    get: () => selected.value !== null,
    set: (open: boolean) => {
      if (!open) closeDetail()
    }
  })

  function onRowContextMenu(event: MouseEvent, file: CloudFile) {
    openRowCtxMenu(event, file, {
      isSelected,
      selectOnly
    })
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
        label: savingPath.value ? '选择保存位置…' : '下载到',
        key: 'download',
        disabled: busy || liveBlocked || savingPath.value
      })
    } else if (multi && downloadableSelected.value.length > 0) {
      options.push({
        label: batchRunning.value ? '正在加入…' : '下载所选',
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
        label: '移动',
        key: 'move',
        disabled: busy || liveBlocked || inSearch
      })
      options.push({
        label: '复制',
        key: 'copy',
        disabled: busy || liveBlocked || inSearch
      })
      options.push({
        label: '删除',
        key: 'delete',
        disabled: busy || liveBlocked || inSearch
      })
    }

    return options
  })

  function onCtxMenuSelect(key: string | number) {
    closeCtxMenu()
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

  return {
    activateFile,
    analyzeSpeedFlow,
    analyzingSpeed,
    ascending,
    authenticated,
    batchError,
    batchNotice,
    batchRunning,
    beginTransfer,
    bottomSummary,
    canGoUp,
    cancelTransfer,
    clearFileSelection,
    clearSearch,
    closeBatchNotice,
    closeMutationNotice,
    commitTransferHere,
    count,
    ctxMenuOptions,
    ctxMenuShow,
    ctxMenuX,
    ctxMenuY,
    currentFolderName,
    detail,
    detailError,
    detailLoading,
    detailOpen,
    downloadStartError,
    downloadableSelected,
    dropActive,
    files,
    filesError,
    filesLoading,
    filter,
    filterOptions,
    formatDate,
    formatSize,
    goRoot,
    goToPath,
    goUp,
    hasMore,
    invertSelection,
    loadFiles,
    mutationNotice,
    newFolderName,
    newFolderOpen,
    offset,
    onCtxMenuSelect,
    onCtxMenuShowUpdate,
    onEmptyContextMenu,
    onRowContextMenu,
    openNewFolderForm,
    order,
    orderOptions,
    pageSize,
    pageSizeOptions,
    path,
    pendingTransfer,
    planningFolderId,
    playingFile,
    reloadFirstPage,
    renameDraft,
    requestDeleteCurrent,
    requestDeleteSelected,
    rowChecked,
    savingPath,
    searchActive,
    searchInCurrentFolder,
    searchInput,
    selectAllPage,
    selected,
    selectedItems,
    startBatchDownloadFlow,
    startDownloadFlow,
    startFolderDownloadFlow,
    submitNewFolder,
    submitRename,
    submitSearch,
    toggleOrder,
    toggleSelected,
    toggleStarFlow,
    typeLabel,
    uploadLocalFiles,
    uploadRunning,
    uploadStartError,
    writeError,
    writing
  }
}
