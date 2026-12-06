import { getCurrentWebview } from '@tauri-apps/api/webview'
import { type DropdownDividerOption, type DropdownOption } from 'naive-ui'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  addOfflineBt,
  addOfflineUrls,
  cancelOfflineTorrentPreview,
  clearOfflineTasks,
  confirmOfflineTorrentLocal,
  createFolder,
  deleteOfflineTask,
  fetchOfflineQuota,
  getFileDetail,
  listFiles,
  listOfflineTasks,
  pickDownloadDirectory,
  pickExportCsvDestination,
  pickOfflineLinkFile,
  pickSaveDestination,
  pickTorrentFiles,
  planFolderDownload,
  previewOfflineBt,
  previewOfflineTorrentLocal,
  readLocalTextFile,
  setStar,
  startBatchDownload,
  startDownload,
  toDesktopError,
  writeLocalTextFile,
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
} from '../api'
import { message } from '../ui/naive'
import { useConfirm } from './useConfirm'
import { useContextMenu } from './useContextMenu'
import { useDownloads } from './useDownloads'
import { useRowSelection } from './useRowSelection'
import { bumpOfflineActiveCount } from './useOfflineActiveCount'
import { takePendingMagnetUrls, usePendingMagnetUrls } from './useMagnetDeepLink'
import { useSession } from './useSession'
import { formatBytes, formatDate } from '../utils/format'
import { isEditableKeyboardTarget } from '../utils/keyboard'

type OfflineFilterType = 'name' | 'regex' | 'hash' | 'url'
type OfflineFilterStatus = 'all' | 'done' | 'failed' | 'inProgress'
type OfflineExportScope = 'unfinished' | 'finished' | 'all'

export function useCloudDownloadPage() {
  const { authenticated, currentAccountId, liveAccessError, handleAuthError } = useSession()
  const accountId = currentAccountId.value
  let disposed = false
  function accountIsCurrent() {
    return !disposed && !!accountId && accountId === currentAccountId.value && !liveAccessError()
  }
  const router = useRouter()
  const { mergeDownloadView } = useDownloads()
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
  const addResultSummary = computed(() => {
    if (!addOutcomes.value?.length) return null
    const counts = { added: 0, failed: 0, unconfirmed: 0, notSubmitted: 0 }
    for (const outcome of addOutcomes.value) counts[outcome.status] += 1
    return `成功 ${counts.added} 条 · 失败 ${counts.failed} 条 · 待核对 ${counts.unconfirmed} 条 · 未提交 ${counts.notSubmitted} 条`
  })

  const torrentFileId = ref('')
  const btResult = ref<AddOfflineBtResult | null>(null)
  const torrentLocalOutcomes = ref<AddOfflineTorrentLocalOutcome[] | null>(null)

  type TorrentPreviewSource =
    { kind: 'cloud'; torrentFileId: string } | { kind: 'local'; sessionId: string; path: string }

  const torrentPreview = ref<TorrentPreview | null>(null)
  const torrentPreviewSource = ref<TorrentPreviewSource | null>(null)
  const torrentWanted = ref<Set<number>>(new Set())
  const previewingTorrent = ref(false)

  const {
    ctxMenuShow,
    ctxMenuX,
    ctxMenuY,
    ctxTarget,
    closeCtxMenu,
    onCtxMenuShowUpdate,
    onEmptyContextMenu,
    onRowContextMenu: openRowCtxMenu
  } = useContextMenu<OfflineTask>()

  const {
    selectedIds: selectedHashes,
    selectedItems: selectedTasks,
    rowChecked,
    toggleSelected,
    selectAllPage,
    invertSelection,
    clearSelection
  } = useRowSelection(tasks, (task) => task.infoHash)

  const quotaLabel = computed(() => {
    if (!quota.value) return null
    const remaining =
      quota.value.surplus !== null
        ? quota.value.surplus
        : Math.max(0, quota.value.count - quota.value.used)
    return `配额剩 ${remaining} / 总 ${quota.value.count}（已用 ${quota.value.used}）`
  })

  const loggedOut = computed(() => !authenticated.value)
  const hasDownloadableSelected = computed(() => selectedTasks.value.some(isCompletedWithFile))
  const hasCopyableSelected = computed(() =>
    selectedTasks.value.some((task) => Boolean(taskLink(task)))
  )
  const hasRetryableSelected = computed(() =>
    selectedTasks.value.some((task) => task.status === -1 && Boolean(task.url.trim()))
  )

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
  const folderPickerHasMore = ref(false)
  const folderPickerOffset = ref(0)
  const folderPickerRetryId = ref('0')
  const folderPickerRetryOffset = ref(0)
  let folderPickerRequest = 0

  const filterModalOpen = ref(false)
  const filterType = ref<OfflineFilterType>('name')
  const filterKeyword = ref('')
  const filterStatus = ref<OfflineFilterStatus>('all')
  const filterMaxPages = ref(5)
  const filterActive = ref(false)
  const filterError = ref<DesktopError | null>(null)
  const filterSummary = ref('')

  const exportModalOpen = ref(false)
  const exportScope = ref<OfflineExportScope>('all')
  const exporting = ref(false)

  const folderPickerCurrentName = computed(() => {
    const last = folderPickerPath.value[folderPickerPath.value.length - 1]
    return (
      last?.name || (folderPickerId.value === '0' ? '根目录' : `文件夹 ${folderPickerId.value}`)
    )
  })

  function openAddModal(mode: 'urls' | 'bt') {
    addMode.value = mode
    addModalOpen.value = true
    writeError.value = null
    addOutcomes.value = null
    btResult.value = null
    torrentLocalOutcomes.value = null
  }

  function applyPendingMagnets() {
    const magnets = takePendingMagnetUrls()
    if (magnets.length === 0) return
    urlInput.value = magnets.join('\n')
    openAddModal('urls')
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
    folderPickerRequest += 1
    folderPickerLoading.value = false
    txtCreateFolder.value = false
    txtSourceName.value = ''
    dropActive.value = false
    void clearTorrentPreview()
  }

  const { pendingMagnetUrls } = usePendingMagnetUrls()

  onMounted(() => {
    if (authenticated.value) {
      void refreshAll()
    }
    void setupModalDrop()
    applyPendingMagnets()
    window.addEventListener('keydown', onCloudKeydown)
  })

  onUnmounted(() => {
    disposed = true
    listRequest += 1
    dropUnlisten?.()
    dropUnlisten = null
    window.removeEventListener('keydown', onCloudKeydown)
  })

  watch(authenticated, (value) => {
    if (value) void refreshAll()
  })

  watch(pendingMagnetUrls, (urls) => {
    if (urls.length > 0) applyPendingMagnets()
  })

  async function refreshAll() {
    if (!accountIsCurrent()) return
    await Promise.all([loadTasks(1), loadQuota()])
    bumpOfflineActiveCount()
  }

  async function loadQuota() {
    if (!accountIsCurrent()) return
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
    if (!accountIsCurrent()) return
    const gate = liveAccessError()
    if (gate) {
      listError.value = gate
      return
    }
    const request = ++listRequest
    loading.value = true
    listError.value = null
    filterActive.value = false
    filterSummary.value = ''
    try {
      const result = await listOfflineTasks({ page: nextPage })
      if (request !== listRequest) return
      tasks.value = result.tasks
      page.value = result.page
      pageCount.value = result.pageCount
      count.value = result.count
      hasMore.value = result.hasMore
      clearSelection()
    } catch (error) {
      if (request !== listRequest) return
      const normalized = toDesktopError(error)
      listError.value = normalized
      await handleAuthError(normalized)
    } finally {
      if (request === listRequest) loading.value = false
    }
  }

  function statusLabel(status: number): string {
    if (status === -1) return '失败'
    if (status === 0) return '分配中'
    if (status === 1) return '下载中'
    if (status === 2) return '已完成'
    return `未知(${status})`
  }

  function isCompletedWithFile(task: OfflineTask): boolean {
    return task.status === 2 && Boolean(task.fileId)
  }

  function taskLink(task: OfflineTask): string {
    return task.url.trim() || (task.infoHash ? `magnet:?xt=urn:btih:${task.infoHash}` : '')
  }

  async function resolveIsDirectory(task: OfflineTask): Promise<boolean> {
    if (task.isDirectory !== null && task.isDirectory !== undefined) return task.isDirectory
    const detail = await getFileDetail(task.fileId!)
    return detail.isDirectory === true
  }

  function parseUrlInput(raw: string): string[] {
    return raw
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line.length > 0)
  }

  async function submitUrls() {
    if (writing.value) return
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
      if (!folderId || !accountIsCurrent()) return
      const result = await addOfflineUrls(urls, folderId)
      addOutcomes.value = result.outcomes
      const succeeded = result.outcomes.filter((item) => item.status === 'added').length
      const unconfirmed = result.outcomes.some((item) => item.status === 'unconfirmed')
      // 保留可重试项；结果不明的当前批先核对列表，避免自动重复创建。
      urlInput.value = result.outcomes
        .filter((item) => item.status === 'failed' || item.status === 'notSubmitted')
        .map((item) => item.url)
        .join('\n')
      if (result.error) {
        writeError.value = result.error
        await handleAuthError(result.error)
      }
      if (succeeded > 0 || unconfirmed) {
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
    if (source?.kind === 'local' && accountIsCurrent()) {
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
    if (!accountIsCurrent()) return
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
    if (!accountIsCurrent()) return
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
    if (!accountIsCurrent()) return
    addMode.value = 'bt'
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
    if (!accountIsCurrent()) return
    try {
      const paths = await pickTorrentFiles()
      const localPath = paths?.[0]
      if (!localPath || !accountIsCurrent()) return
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
    if (!accountIsCurrent()) return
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
      const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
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
      if (disposed) unlisten()
      else dropUnlisten = unlisten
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
    if (!accountIsCurrent()) return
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
    if (!accountIsCurrent()) return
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
    if (!accountIsCurrent()) return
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
    folderPickerError.value = null
    folderPickerDirs.value = []
    folderPickerHasMore.value = false
    folderPickerOffset.value = 0
    folderPickerId.value = wpPathId.value.trim() || '0'
    folderPickerPath.value = [{ id: '0', name: '根目录' }]
    await loadFolderPicker(folderPickerId.value)
  }

  async function loadFolderPicker(folderId: string, offset = 0) {
    if (!accountIsCurrent()) return
    const request = ++folderPickerRequest
    folderPickerRetryId.value = folderId
    folderPickerRetryOffset.value = offset
    const gate = liveAccessError()
    if (gate) {
      folderPickerError.value = gate
      folderPickerDirs.value = []
      folderPickerHasMore.value = false
      folderPickerLoading.value = false
      return
    }
    folderPickerLoading.value = true
    folderPickerError.value = null
    if (offset === 0) {
      folderPickerDirs.value = []
      folderPickerHasMore.value = false
    }
    try {
      const page = await listFiles({
        folderId,
        offset,
        limit: 200,
        order: 'file_name',
        ascending: true,
        filter: 'all'
      })
      if (request !== folderPickerRequest) return
      const dirs = page.files.filter((file) => file.isDirectory)
      folderPickerDirs.value = offset === 0 ? dirs : [...folderPickerDirs.value, ...dirs]
      folderPickerId.value = folderId
      if (offset === 0) {
        folderPickerPath.value =
          page.path.length > 0
            ? page.path
            : [{ id: folderId, name: folderId === '0' ? '根目录' : folderId }]
      }
      folderPickerOffset.value = page.offset + page.files.length
      folderPickerHasMore.value = page.hasMore
    } catch (error) {
      if (request !== folderPickerRequest) return
      const normalized = toDesktopError(error)
      folderPickerError.value = normalized
      await handleAuthError(normalized)
    } finally {
      if (request === folderPickerRequest) folderPickerLoading.value = false
    }
  }

  function loadMoreFolderPicker() {
    if (folderPickerLoading.value || !folderPickerHasMore.value) return
    void loadFolderPicker(folderPickerId.value, folderPickerOffset.value)
  }

  function retryFolderPicker() {
    void loadFolderPicker(folderPickerRetryId.value, folderPickerRetryOffset.value)
  }

  function goFolderPickerRoot() {
    void loadFolderPicker('0', 0)
  }

  /** 关闭目录弹层后取消未完成请求，避免离开动画期间状态被旧响应覆盖。 */
  function onFolderPickerClosed() {
    if (folderPickerOpen.value) return
    folderPickerRequest += 1
    folderPickerLoading.value = false
    folderPickerError.value = null
  }

  function enterFolderPickerDir(file: CloudFile) {
    void loadFolderPicker(file.id)
  }

  function goFolderPickerPath(item: CloudPath) {
    void loadFolderPicker(item.id)
  }

  function confirmFolderPicker() {
    if (folderPickerLoading.value || folderPickerError.value) return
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

  async function viewTask(task: OfflineTask) {
    if (!accountIsCurrent()) return
    if (!isCompletedWithFile(task)) {
      message.info('仅已完成且有云端文件的任务可查看所在目录')
      return
    }
    try {
      const isDir = await resolveIsDirectory(task)
      if (!accountIsCurrent()) return
      if (isDir) {
        void router.push({ name: 'files', query: { folderId: task.fileId } })
      } else {
        void router.push({ name: 'files', query: { folderId: task.wpPathId || '0' } })
      }
    } catch (error) {
      const normalized = toDesktopError(error)
      await handleAuthError(normalized)
      message.error(normalized.message)
    }
  }

  async function downloadSelectedTasks() {
    if (!accountIsCurrent() || writing.value) return
    if (selectedTasks.value.length === 0) {
      message.warning('请先选择要下载的任务')
      return
    }
    const targets = selectedTasks.value.filter(isCompletedWithFile)
    if (targets.length === 0) {
      message.warning('所选任务均未完成或缺少文件 ID，无法下载')
      return
    }
    const ownerAccountId = currentAccountId.value!
    writing.value = true
    writeError.value = null
    try {
      const items: Array<{ task: OfflineTask; isDir: boolean }> = []
      for (const task of targets) {
        if (!accountIsCurrent()) return
        items.push({ task, isDir: await resolveIsDirectory(task) })
      }
      if (!accountIsCurrent()) return
      const single = items[0]
      if (items.length === 1 && single && !single.isDir) {
        const dest = await pickSaveDestination(single.task.name || single.task.fileId!)
        if (!dest || !accountIsCurrent()) return
        const view = await startDownload(single.task.fileId!, dest, ownerAccountId)
        mergeDownloadView(view, ownerAccountId)
        message.success('该任务已添加到下载列表')
        return
      }
      const batchItems: Array<{ fileId: string; relativePath: string }> = []
      let truncated = false
      for (const { task, isDir } of items) {
        if (!accountIsCurrent()) return
        const fileId = task.fileId!
        if (isDir) {
          const plan = await planFolderDownload(fileId)
          if (plan.truncated) truncated = true
          const prefix = items.length > 1 ? `${task.name || fileId}/` : ''
          for (const file of plan.files) {
            batchItems.push({
              fileId: file.fileId,
              relativePath: prefix ? `${prefix}${file.relativePath}` : file.relativePath
            })
          }
        } else {
          batchItems.push({ fileId, relativePath: task.name || fileId })
        }
      }
      if (batchItems.length === 0) {
        message.warning('所选目录下没有可下载的文件')
        return
      }
      if (batchItems.length > 500) {
        message.warning('所选文件超过 500 个，无法一次下载')
        return
      }
      const dir = await pickDownloadDirectory()
      if (!dir || !accountIsCurrent()) return
      const outcomes = await startBatchDownload(dir, batchItems, ownerAccountId)
      let ok = 0
      let fail = 0
      for (const outcome of outcomes) {
        if (outcome.task) {
          mergeDownloadView(outcome.task, ownerAccountId)
          ok += 1
        } else {
          fail += 1
        }
      }
      if (fail === 0 && !truncated) {
        message.success(`已添加 ${ok} 个下载任务`)
      } else if (truncated) {
        message.warning(
          `已添加 ${ok} 个下载任务（超过 500 的部分未加入）${fail > 0 ? `，${fail} 个失败` : ''}`
        )
      } else {
        message.warning(`已添加 ${ok} 个下载任务，${fail} 个失败`)
      }
    } catch (error) {
      const normalized = toDesktopError(error)
      writeError.value = normalized
      await handleAuthError(normalized)
      message.error(normalized.message)
    } finally {
      writing.value = false
    }
  }

  async function starSelectedTasks() {
    if (!accountIsCurrent() || writing.value) return
    const targets = selectedTasks.value.filter(isCompletedWithFile)
    if (targets.length === 0) {
      message.warning('所选任务暂无可星标的已完成文件')
      return
    }
    writing.value = true
    writeError.value = null
    let okCount = 0
    try {
      for (const task of targets) {
        if (!accountIsCurrent()) return
        try {
          await setStar(task.fileId!, true)
          okCount += 1
        } catch (error) {
          const normalized = toDesktopError(error)
          writeError.value = normalized
          await handleAuthError(normalized)
        }
      }
      if (okCount > 0) message.success(`已星标 ${okCount} 个文件`)
    } finally {
      writing.value = false
    }
  }

  async function copySelectedLinks() {
    const links = selectedTasks.value.map(taskLink).filter(Boolean)
    if (links.length === 0) {
      message.warning('选中的任务没有可复制的链接')
      return
    }
    try {
      await navigator.clipboard.writeText(links.join('\n'))
      message.success(`已复制 ${links.length} 个任务链接到剪贴板`)
    } catch {
      message.error('复制链接失败，请检查剪贴板权限')
    }
  }

  function requestRetrySelected() {
    if (!accountIsCurrent() || writing.value) return
    const targets = selectedTasks.value.filter(
      (task) => task.status === -1 && Boolean(task.url.trim())
    )
    if (targets.length === 0) {
      message.warning('请选中失败且包含原始链接的任务')
      return
    }
    askConfirm({
      title: '重试离线任务',
      body: `确定要重试选中的 ${targets.length} 个失败任务吗？\n重试将删除原任务并重新添加到离线下载队列，注意：重试任务仍需消耗离线配额。`,
      confirmLabel: '重试',
      danger: false,
      run: async () => {
        writing.value = true
        writeError.value = null
        try {
          const deleted: OfflineTask[] = []
          for (const task of targets) {
            if (!accountIsCurrent()) return
            try {
              await deleteOfflineTask(task.infoHash, false)
              deleted.push(task)
            } catch (error) {
              const normalized = toDesktopError(error)
              writeError.value = normalized
              await handleAuthError(normalized)
            }
          }
          if (deleted.length === 0) return
          const groups = new Map<string, string[]>()
          for (const task of deleted) {
            const dirId = task.wpPathId || '0'
            const urls = groups.get(dirId)
            if (urls) urls.push(task.url)
            else groups.set(dirId, [task.url])
          }
          let submitted = 0
          for (const [dirId, groupUrls] of groups) {
            if (!accountIsCurrent()) return
            const result = await addOfflineUrls(groupUrls, dirId)
            submitted += result.outcomes.filter((item) => item.status === 'added').length
            if (result.error) {
              writeError.value = result.error
              await handleAuthError(result.error)
            }
          }
          await refreshAll()
          message.success(`已重新提交 ${submitted} 个任务`)
        } finally {
          writing.value = false
        }
      }
    })
  }

  function openFilterModal() {
    filterError.value = null
    filterModalOpen.value = true
  }

  async function submitFilter() {
    if (!accountIsCurrent()) return
    const keyword = filterKeyword.value.trim()
    if (filterStatus.value === 'all' && !keyword) {
      filterError.value = { code: 'INVALID_QUERY', message: '请输入关键词或选择任务状态' }
      return
    }
    let regex: RegExp | null = null
    if (keyword && filterType.value === 'regex') {
      try {
        regex = new RegExp(keyword, 'i')
      } catch {
        filterError.value = { code: 'INVALID_QUERY', message: '正则表达式格式无效' }
        return
      }
    }
    const maxPages = Math.min(20, Math.max(1, Math.trunc(Number(filterMaxPages.value) || 5)))
    filterMaxPages.value = maxPages
    const kw = keyword.toLowerCase()
    const request = ++listRequest
    loading.value = true
    filterError.value = null
    listError.value = null
    try {
      const matched: OfflineTask[] = []
      let scannedPages = 0
      for (let p = 1; p <= maxPages; p += 1) {
        if (request !== listRequest || !accountIsCurrent()) return
        const res = await listOfflineTasks({ page: p })
        if (request !== listRequest || !accountIsCurrent()) return
        scannedPages += 1
        for (const task of res.tasks) {
          if (filterStatus.value === 'done' && task.status !== 2) continue
          if (filterStatus.value === 'failed' && task.status !== -1) continue
          if (filterStatus.value === 'inProgress' && task.status !== 0 && task.status !== 1) {
            continue
          }
          if (keyword) {
            const hit =
              filterType.value === 'name'
                ? task.name.toLowerCase().includes(kw)
                : filterType.value === 'regex'
                  ? regex !== null && regex.test(task.name)
                  : filterType.value === 'hash'
                    ? task.infoHash.toLowerCase().includes(kw)
                    : taskLink(task).toLowerCase().includes(kw)
            if (!hit) continue
          }
          matched.push(task)
        }
        if (!res.hasMore) break
      }
      if (request !== listRequest) return
      tasks.value = matched
      count.value = matched.length
      page.value = 1
      pageCount.value = 1
      hasMore.value = false
      filterActive.value = true
      filterSummary.value = `已扫描 ${scannedPages} 页，匹配 ${matched.length} 个任务`
      filterModalOpen.value = false
      clearSelection()
    } catch (error) {
      if (request !== listRequest) return
      const normalized = toDesktopError(error)
      filterError.value = normalized
      await handleAuthError(normalized)
    } finally {
      if (request === listRequest) loading.value = false
    }
  }

  function resetFilterForm() {
    filterType.value = 'name'
    filterKeyword.value = ''
    filterStatus.value = 'all'
    filterMaxPages.value = 5
    filterError.value = null
  }

  function resetFilter() {
    filterActive.value = false
    filterSummary.value = ''
    filterKeyword.value = ''
    filterStatus.value = 'all'
    void loadTasks(1)
  }

  function openExportModal() {
    exportModalOpen.value = true
  }

  async function submitExportLinks() {
    if (!accountIsCurrent() || exporting.value) return
    exporting.value = true
    try {
      const first = await listOfflineTasks({ page: 1 })
      if (!accountIsCurrent()) return
      const collected = first.tasks.slice()
      const totalPages = Math.min(first.pageCount || 1, 200)
      for (let p = 2; p <= totalPages; p += 1) {
        if (!accountIsCurrent()) return
        const res = await listOfflineTasks({ page: p })
        collected.push(...res.tasks)
        if (!res.hasMore) break
      }
      const scope = exportScope.value
      const filtered = collected.filter((task) => {
        if (scope === 'finished') return task.status === 2
        if (scope === 'unfinished') return task.status !== 2
        return true
      })
      if (filtered.length === 0) {
        message.warning('没有可导出的链接')
        return
      }
      const cell = (value: string) => `"${value.replaceAll('"', '""')}"`
      const csv = [
        `\uFEFF任务名称,状态,大小,进度,链接,哈希`,
        ...filtered.map((task) =>
          [
            cell(task.name),
            cell(statusLabel(task.status)),
            cell(String(task.size)),
            cell(String(task.percentDone)),
            cell(taskLink(task)),
            cell(task.infoHash)
          ].join(',')
        )
      ].join('\n')
      const dest = await pickExportCsvDestination(`115离线任务_${scope}.csv`)
      if (!dest || !accountIsCurrent()) return
      await writeLocalTextFile(dest, csv)
      exportModalOpen.value = false
      message.success(`已导出 ${filtered.length} 条任务链接`)
    } catch (error) {
      const normalized = toDesktopError(error)
      await handleAuthError(normalized)
      message.error(normalized.message)
    } finally {
      exporting.value = false
    }
  }

  function onCloudKeydown(event: KeyboardEvent) {
    if (event.isComposing || event.defaultPrevented) return
    if (isEditableKeyboardTarget(event.target)) return
    if (
      addModalOpen.value ||
      filterModalOpen.value ||
      exportModalOpen.value ||
      folderPickerOpen.value
    ) {
      return
    }
    const meta = event.metaKey || event.ctrlKey
    const key = event.key
    if (meta && (key === 'n' || key === 'N')) {
      event.preventDefault()
      openAddModal('urls')
      return
    }
    if (key === 'Enter') {
      const only = selectedTasks.value[0]
      if (selectedTasks.value.length === 1 && only && isCompletedWithFile(only)) {
        event.preventDefault()
        void viewTask(only)
      }
      return
    }
    if (meta && (key === 'd' || key === 'D')) {
      if (hasDownloadableSelected.value) {
        event.preventDefault()
        void downloadSelectedTasks()
      }
      return
    }
    if (meta && (key === 'c' || key === 'C')) {
      if (!window.getSelection()?.toString() && selectedTasks.value.length > 0) {
        event.preventDefault()
        void copySelectedLinks()
      }
      return
    }
    if (key === 'Delete' || key === 'Backspace') {
      if (selectedTasks.value.length > 0) {
        event.preventDefault()
        requestDeleteSelected(false)
      }
    }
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
            if (!accountIsCurrent()) return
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
    return flag === 'doneWithFile' || flag === 'allWithFile'
      ? '任务对应的云端源文件会一并删除，'
      : ''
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

  function onRowContextMenu(event: MouseEvent, task: OfflineTask) {
    openRowCtxMenu(event, task, {
      isSelected: (entry) => selectedHashes.value.has(entry.infoHash),
      selectOnly: (entry) => {
        selectedHashes.value = new Set([entry.infoHash])
      }
    })
  }

  const ctxMenuOptions = computed((): Array<DropdownOption | DropdownDividerOption> => {
    const busy = writing.value || loading.value || loggedOut.value
    const filterExportClear: Array<DropdownOption | DropdownDividerOption> = [
      { label: '筛选任务…', key: 'filter', disabled: loading.value || loggedOut.value },
      { label: '导出链接…', key: 'export', disabled: exporting.value || loggedOut.value },
      { type: 'divider', key: 'd-clear' },
      { label: '清空已完成', key: 'clear-done', disabled: busy },
      { label: '清空失败', key: 'clear-failed', disabled: busy },
      { label: '清空进行中', key: 'clear-in-progress', disabled: busy },
      { label: '清空全部', key: 'clear-all', disabled: busy },
      { label: '清空已完成（含源文件）', key: 'clear-done-with-file', disabled: busy },
      { label: '清空全部（含源文件）', key: 'clear-all-with-file', disabled: busy },
      { type: 'divider', key: 'd-refresh' },
      { label: '刷新', key: 'refresh', disabled: loading.value || loggedOut.value }
    ]
    if (ctxTarget.value && selectedTasks.value.length > 0) {
      const n = selectedTasks.value.length
      const first = selectedTasks.value[0]
      return [
        {
          label: '查看',
          key: 'view',
          disabled: busy || n !== 1 || !first || !isCompletedWithFile(first)
        },
        { label: '下载', key: 'download', disabled: busy || !hasDownloadableSelected.value },
        { label: '星标', key: 'star', disabled: busy || !hasDownloadableSelected.value },
        { label: '复制链接', key: 'copy-link', disabled: busy || !hasCopyableSelected.value },
        { label: '重试', key: 'retry', disabled: busy || !hasRetryableSelected.value },
        { type: 'divider', key: 'd-delete' },
        {
          label: n > 1 ? `删除所选（${n}）` : '删除任务',
          key: 'delete',
          disabled: busy
        },
        {
          label: n > 1 ? `删除所选并删源文件（${n}）` : '删除任务与源文件',
          key: 'delete-with-file',
          disabled: busy
        },
        { type: 'divider', key: 'd-filter' },
        ...filterExportClear
      ]
    }
    return [
      { label: '添加链接任务', key: 'add-urls', disabled: loggedOut.value },
      { label: '添加 BT 种子任务', key: 'add-bt', disabled: loggedOut.value },
      { type: 'divider', key: 'd-filter' },
      ...filterExportClear
    ]
  })

  function onCtxMenuSelect(key: string | number) {
    closeCtxMenu()
    const action = String(key)

    switch (action) {
      case 'view': {
        const only = selectedTasks.value[0]
        if (selectedTasks.value.length === 1 && only) void viewTask(only)
        break
      }
      case 'download':
        void downloadSelectedTasks()
        break
      case 'star':
        void starSelectedTasks()
        break
      case 'copy-link':
        void copySelectedLinks()
        break
      case 'retry':
        requestRetrySelected()
        break
      case 'filter':
        openFilterModal()
        break
      case 'export':
        openExportModal()
        break
      case 'add-urls':
        openAddModal('urls')
        break
      case 'add-bt':
        openAddModal('bt')
        break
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
  return {
    openAddModal,
    onAddMenuSelect,
    closeAddModal,
    onAddModalClosed,
    refreshAll,
    loadTasks,
    statusLabel,
    submitUrls,
    clearTorrentPreview,
    toggleTorrentFile,
    toggleTorrentSelectAll,
    previewBtFromCloud,
    previewBtFromLocal,
    confirmTorrentAdd,
    pickTxtLinks,
    openFolderPicker,
    enterFolderPickerDir,
    goFolderPickerPath,
    confirmFolderPicker,
    requestDeleteSelected,
    requestClear,
    viewTask,
    downloadSelectedTasks,
    copySelectedLinks,
    requestRetrySelected,
    openFilterModal,
    submitFilter,
    resetFilterForm,
    resetFilter,
    openExportModal,
    submitExportLinks,
    onRowContextMenu,
    onCtxMenuSelect,
    ctxMenuShow,
    ctxMenuX,
    ctxMenuY,
    onCtxMenuShowUpdate,
    onEmptyContextMenu,
    selectedTasks,
    rowChecked,
    toggleSelected,
    selectAllPage,
    invertSelection,
    clearSelection,
    tasks,
    page,
    pageCount,
    count,
    hasMore,
    loading,
    listError,
    quotaError,
    urlInput,
    wpPathId,
    writing,
    writeError,
    addOutcomes,
    addResultSummary,
    torrentFileId,
    btResult,
    torrentLocalOutcomes,
    torrentPreview,
    torrentPreviewSource,
    torrentWanted,
    previewingTorrent,
    quotaLabel,
    loggedOut,
    hasDownloadableSelected,
    hasCopyableSelected,
    hasRetryableSelected,
    torrentWantedCount,
    torrentAllSelected,
    torrentWantedSize,
    addMenuOptions,
    addModalOpen,
    addMode,
    compactMode,
    dropActive,
    txtCreateFolder,
    txtSourceName,
    folderPickerOpen,
    folderPickerPath,
    folderPickerDirs,
    folderPickerLoading,
    folderPickerError,
    folderPickerHasMore,
    loadMoreFolderPicker,
    retryFolderPicker,
    goFolderPickerRoot,
    onFolderPickerClosed,
    folderPickerCurrentName,
    ctxMenuOptions,
    filterModalOpen,
    filterType,
    filterKeyword,
    filterStatus,
    filterMaxPages,
    filterActive,
    filterError,
    filterSummary,
    exportModalOpen,
    exportScope,
    exporting,
    formatBytes,
    formatDate
  }
}
