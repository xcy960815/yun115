import { type DropdownDividerOption, type DropdownOption } from 'naive-ui'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import type { DownloadTaskView, UploadTaskView } from '../api'
import { useConfirm } from './useConfirm'
import { useContextMenu } from './useContextMenu'
import { useRowSelection } from './useRowSelection'
import { useDownloads } from './useDownloads'
import { useSession } from './useSession'
import { useUploads } from './useUploads'
import { formatBytes } from '../utils/format'
import { isEditableKeyboardTarget } from '../utils/keyboard'

export function useDownloadsPage() {
  type TransferTab = 'downloads' | 'uploads'

  const { authenticated } = useSession()
  const { askConfirm } = useConfirm()

  const {
    downloads,
    downloadError,
    syncDownloadSnapshot,
    cancelDownloadFlow,
    pauseDownloadFlow,
    resumeDownloadFlow,
    retryDownloadFlow,
    removeDownloadTasksFlow,
    clearCompletedDownloadsFlow,
    pauseAllDownloadsFlow,
    startAllDownloadsFlow,
    clearDownloadError,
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
    pauseUploadFlow,
    resumeUploadFlow,
    retryUploadFlow,
    revealUploadedFile,
    removeUploadTasksFlow,
    clearCompletedUploadsFlow,
    pauseAllUploadsFlow,
    startAllUploadsFlow,
    uploadStatusText,
    uploadPercent
  } = useUploads()

  const activeTab = ref<TransferTab>('downloads')

  const downloadSelection = useRowSelection(downloads, (task) => task.id)
  const uploadSelection = useRowSelection(uploads, (task) => task.id)

  const {
    ctxMenuShow,
    ctxMenuX,
    ctxMenuY,
    ctxTarget,
    closeCtxMenu,
    onCtxMenuShowUpdate,
    onEmptyContextMenu,
    onRowContextMenu: openRowCtxMenu
  } = useContextMenu<DownloadTaskView | UploadTaskView>()

  const currentTasks = computed<Array<DownloadTaskView | UploadTaskView>>(() =>
    activeTab.value === 'downloads' ? downloads.value : uploads.value
  )
  const selectedTasks = computed(() =>
    activeTab.value === 'downloads'
      ? downloadSelection.selectedItems.value
      : uploadSelection.selectedItems.value
  )
  const selectedBytes = computed(() =>
    selectedTasks.value.reduce((total, task) => total + task.bytesTotal, 0)
  )
  const unfinishedCount = computed(
    () =>
      currentTasks.value.filter(
        (task) => task.status !== 'completed' && task.status !== 'cancelled'
      ).length
  )
  const currentError = computed(() =>
    activeTab.value === 'downloads' ? downloadError.value : uploadError.value
  )

  function isDownloadTask(task: DownloadTaskView | UploadTaskView): task is DownloadTaskView {
    return 'destination' in task
  }

  const totalSpeedBps = computed(() => {
    const active = activeTab.value === 'downloads' ? 'downloading' : 'uploading'
    return currentTasks.value.reduce(
      (total, task) => total + (task.status === active ? (task.speedBps ?? 0) : 0),
      0
    )
  })
  const hasStartableAll = computed(() =>
    currentTasks.value.some(
      (task) => task.status === 'paused' || task.status === 'failed' || task.status === 'cancelled'
    )
  )
  const hasPausableAll = computed(() =>
    activeTab.value === 'downloads'
      ? currentTasks.value.some((task) => task.status === 'queued' || task.status === 'downloading')
      : currentTasks.value.some(
          (task) =>
            task.status === 'queued' || task.status === 'hashing' || task.status === 'uploading'
        )
  )
  const hasCompletedAll = computed(() =>
    currentTasks.value.some((task) => task.status === 'completed')
  )
  const canStartSelected = computed(() =>
    selectedTasks.value.some(
      (task) => task.status === 'paused' || task.status === 'failed' || task.status === 'cancelled'
    )
  )
  const canPauseSelected = computed(() =>
    activeTab.value === 'downloads'
      ? selectedTasks.value.some(
          (task) => task.status === 'queued' || task.status === 'downloading'
        )
      : selectedTasks.value.some(
          (task) =>
            task.status === 'queued' || task.status === 'hashing' || task.status === 'uploading'
        )
  )
  const canCancelSelected = computed(() =>
    selectedTasks.value.some(
      (task) =>
        task.status !== 'completed' && task.status !== 'cancelled' && task.status !== 'failed'
    )
  )
  const singleSelected = computed(() =>
    selectedTasks.value.length === 1 ? selectedTasks.value[0] : null
  )
  const canRevealSelected = computed(() => {
    const task = singleSelected.value
    if (!task) return false
    return isDownloadTask(task) ? task.status === 'completed' : true
  })

  function formatSpeed(bps: number) {
    return `${formatBytes(bps)}/s`
  }

  function refreshAll() {
    void syncDownloadSnapshot()
    void syncUploadSnapshot()
  }

  function switchTab(tab: TransferTab) {
    activeTab.value = tab
  }

  function activeSelection() {
    return activeTab.value === 'downloads' ? downloadSelection : uploadSelection
  }

  function rowChecked(task: DownloadTaskView | UploadTaskView) {
    return activeSelection().selectedIds.value.has(task.id)
  }

  function toggleSelected(task: DownloadTaskView | UploadTaskView) {
    const selection = activeSelection()
    const next = new Set(selection.selectedIds.value)
    if (next.has(task.id)) next.delete(task.id)
    else next.add(task.id)
    selection.selectedIds.value = next
  }

  function selectAllPage() {
    activeSelection().selectAllPage()
  }

  function invertSelection() {
    activeSelection().invertSelection()
  }

  function clearSelection() {
    activeSelection().clearSelection()
  }

  function onRowContextMenu(event: MouseEvent, task: DownloadTaskView | UploadTaskView) {
    const selection = activeSelection()
    openRowCtxMenu(event, task, {
      isSelected: (entry) => selection.selectedIds.value.has(entry.id),
      selectOnly: (entry) => {
        selection.selectedIds.value = new Set([entry.id])
      }
    })
  }

  async function openOrRedownload(task: DownloadTaskView) {
    const ok = await openDownloadedFile(task)
    if (ok) return
    clearDownloadError()
    askConfirm({
      title: '文件不存在或无法打开',
      body: `任务「${task.fileName}」的本地文件无法打开（可能已被移动或删除）。是否重新下载该任务？`,
      confirmLabel: '重新下载',
      danger: false,
      run: () => retryDownloadFlow(task)
    })
  }

  async function startSelected() {
    for (const task of selectedTasks.value) {
      if (task.status === 'paused') {
        if (isDownloadTask(task)) await resumeDownloadFlow(task)
        else await resumeUploadFlow(task)
      } else if (task.status === 'failed' || task.status === 'cancelled') {
        if (isDownloadTask(task)) await retryDownloadFlow(task)
        else await retryUploadFlow(task)
      }
    }
  }

  async function pauseSelected() {
    for (const task of selectedTasks.value) {
      if (isDownloadTask(task)) {
        if (task.status === 'queued' || task.status === 'downloading') await pauseDownloadFlow(task)
      } else if (
        task.status === 'queued' ||
        task.status === 'hashing' ||
        task.status === 'uploading'
      ) {
        await pauseUploadFlow(task)
      }
    }
  }

  async function cancelSelected() {
    for (const task of selectedTasks.value) {
      if (task.status === 'completed' || task.status === 'cancelled' || task.status === 'failed') {
        continue
      }
      if (isDownloadTask(task)) await cancelDownloadFlow(task)
      else await cancelUploadFlow(task)
    }
  }

  function startAll() {
    if (activeTab.value === 'downloads') void startAllDownloadsFlow()
    else void startAllUploadsFlow()
  }

  function pauseAll() {
    if (activeTab.value === 'downloads') void pauseAllDownloadsFlow()
    else void pauseAllUploadsFlow()
  }

  function openSelectedFolder() {
    const task = singleSelected.value
    if (!task) return
    if (isDownloadTask(task)) void revealDownloadedFile(task)
    else void revealUploadedFile(task)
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
        const removed =
          activeTab.value === 'downloads'
            ? await clearCompletedDownloadsFlow()
            : await clearCompletedUploadsFlow()
        if (removed.length > 0) {
          const selectedIds = activeSelection().selectedIds
          const next = new Set(selectedIds.value)
          for (const id of removed) next.delete(id)
          selectedIds.value = next
        }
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
        const removed =
          activeTab.value === 'downloads'
            ? await removeDownloadTasksFlow(ids, deleteFile)
            : await removeUploadTasksFlow(ids)
        const selectedIds = activeSelection().selectedIds
        const next = new Set(selectedIds.value)
        for (const id of removed) next.delete(id)
        selectedIds.value = next
      }
    })
  }

  function onRowDblClick(task: DownloadTaskView | UploadTaskView) {
    if (isDownloadTask(task)) {
      switch (task.status) {
        case 'completed':
          void openOrRedownload(task)
          break
        case 'queued':
        case 'downloading':
          void pauseDownloadFlow(task)
          break
        case 'paused':
          void resumeDownloadFlow(task)
          break
        case 'failed':
        case 'cancelled':
          void retryDownloadFlow(task)
          break
      }
      return
    }
    switch (task.status) {
      case 'completed':
        void revealUploadedFile(task)
        break
      case 'queued':
      case 'hashing':
      case 'uploading':
        void pauseUploadFlow(task)
        break
      case 'paused':
        void resumeUploadFlow(task)
        break
      case 'failed':
      case 'cancelled':
        void retryUploadFlow(task)
        break
    }
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.isComposing || event.defaultPrevented) return
    if (isEditableKeyboardTarget(event.target)) return

    const meta = event.metaKey || event.ctrlKey
    const key = event.key

    if (key === 'F5' || (meta && (key === 'r' || key === 'R'))) {
      event.preventDefault()
      refreshAll()
      return
    }

    if (meta && (key === 'a' || key === 'A')) {
      event.preventDefault()
      selectAllPage()
      return
    }

    if (key === 'Delete' || key === 'Backspace') {
      if (selectedTasks.value.length === 0) return
      event.preventDefault()
      requestRemoveSelected(false)
    }
  }

  onMounted(() => {
    void syncDownloadSnapshot()
    void syncUploadSnapshot()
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
      options.push({
        label: count > 1 ? `暂停所选（${count}）` : '暂停',
        key: 'pause-selected'
      })
    }
    if (canCancelSelected.value) {
      options.push({
        label: count > 1 ? `取消所选（${count}）` : '取消',
        key: 'cancel-selected'
      })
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
    options.push({
      label: count > 1 ? `移除所选（${count}）…` : '移除…',
      key: 'remove'
    })
    if (activeTab.value === 'downloads') {
      options.push({
        label: count > 1 ? `移除所选并删文件（${count}）…` : '移除并删除文件…',
        key: 'remove-with-file'
      })
    }

    options.push({ type: 'divider', key: 'd-all' })
    options.push(...listActions)
    options.push({ type: 'divider', key: 'd-refresh' })
    options.push({ label: '刷新', key: 'refresh' })
    return options
  })

  function onCtxMenuSelect(key: string | number) {
    closeCtxMenu()
    switch (String(key)) {
      case 'refresh':
        refreshAll()
        break
      case 'start-selected':
        void startSelected()
        break
      case 'pause-selected':
        void pauseSelected()
        break
      case 'cancel-selected':
        void cancelSelected()
        break
      case 'open': {
        const task = singleSelected.value
        if (task && isDownloadTask(task)) void openOrRedownload(task)
        break
      }
      case 'reveal':
        openSelectedFolder()
        break
      case 'remove':
        requestRemoveSelected(false)
        break
      case 'remove-with-file':
        requestRemoveSelected(true)
        break
      case 'start-all':
        startAll()
        break
      case 'pause-all':
        pauseAll()
        break
      case 'clear-completed':
        requestClearCompleted()
        break
      default:
        break
    }
  }

  return {
    refreshAll,
    switchTab,
    rowChecked,
    toggleSelected,
    selectAllPage,
    invertSelection,
    clearSelection,
    onRowContextMenu,
    onCtxMenuSelect,
    authenticated,
    downloads,
    cancelDownloadFlow,
    pauseDownloadFlow,
    resumeDownloadFlow,
    retryDownloadFlow,
    openOrRedownload,
    revealDownloadedFile,
    downloadStatusText,
    downloadPercent,
    uploads,
    cancelUploadFlow,
    pauseUploadFlow,
    resumeUploadFlow,
    retryUploadFlow,
    revealUploadedFile,
    uploadStatusText,
    uploadPercent,
    ctxMenuShow,
    ctxMenuX,
    ctxMenuY,
    onCtxMenuShowUpdate,
    onEmptyContextMenu,
    activeTab,
    currentTasks,
    selectedTasks,
    selectedBytes,
    unfinishedCount,
    currentError,
    ctxMenuOptions,
    formatBytes,
    formatSpeed,
    totalSpeedBps,
    hasStartableAll,
    hasPausableAll,
    hasCompletedAll,
    canStartSelected,
    canPauseSelected,
    canRevealSelected,
    startAll,
    pauseAll,
    startSelected,
    pauseSelected,
    openSelectedFolder,
    requestClearCompleted,
    requestRemoveSelected,
    onRowDblClick
  }
}
