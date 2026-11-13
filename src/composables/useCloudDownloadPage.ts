import { getCurrentWebview } from '@tauri-apps/api/webview'
import { type DropdownDividerOption, type DropdownOption } from 'naive-ui'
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
} from '../api'
import { useConfirm } from './useConfirm'
import { useContextMenu } from './useContextMenu'
import { useRowSelection } from './useRowSelection'
import { bumpOfflineActiveCount } from './useOfflineActiveCount'
import { takePendingMagnetUrls, usePendingMagnetUrls } from './useMagnetDeepLink'
import { useSession } from './useSession'
import { formatBytes, formatDate } from '../utils/format'

export function useCloudDownloadPage() {
  const { authenticated, currentAccountId, liveAccessError, handleAuthError } = useSession()
  const accountId = currentAccountId.value
  let disposed = false
  function accountIsCurrent() {
    return !disposed && !!accountId && accountId === currentAccountId.value && !liveAccessError()
  }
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
  })

  onUnmounted(() => {
    disposed = true
    listRequest += 1
    dropUnlisten?.()
    dropUnlisten = null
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
    const options: Array<DropdownOption | DropdownDividerOption> = []

    if (ctxTarget.value && selectedTasks.value.length > 0) {
      const count = selectedTasks.value.length
      options.push({
        label: count > 1 ? `删除所选（${count}）` : '删除任务',
        key: 'delete',
        disabled: busy
      })
      options.push({
        label: count > 1 ? `删除所选并删源文件（${count}）` : '删除任务与源文件',
        key: 'delete-with-file',
        disabled: busy
      })
      options.push({ type: 'divider', key: 'd-clear' })
    }

    options.push({
      label: '清空已完成',
      key: 'clear-done',
      disabled: busy
    })
    options.push({
      label: '清空失败',
      key: 'clear-failed',
      disabled: busy
    })
    options.push({
      label: '清空进行中',
      key: 'clear-in-progress',
      disabled: busy
    })
    options.push({
      label: '清空全部',
      key: 'clear-all',
      disabled: busy
    })
    options.push({
      label: '清空已完成（含源文件）',
      key: 'clear-done-with-file',
      disabled: busy
    })
    options.push({
      label: '清空全部（含源文件）',
      key: 'clear-all-with-file',
      disabled: busy
    })
    options.push({ type: 'divider', key: 'd-refresh' })
    options.push({ label: '刷新', key: 'refresh', disabled: loading.value || loggedOut.value })
    return options
  })

  function onCtxMenuSelect(key: string | number) {
    closeCtxMenu()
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
    formatBytes,
    formatDate
  }
}
