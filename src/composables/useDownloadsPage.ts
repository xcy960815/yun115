import { type DropdownDividerOption, type DropdownOption } from 'naive-ui'
import { computed, onMounted, ref } from 'vue'
import type { DownloadTaskView, UploadTaskView } from '../api'
import { useContextMenu } from './useContextMenu'
import { useRowSelection } from './useRowSelection'
import { useDownloads } from './useDownloads'
import { useSession } from './useSession'
import { useUploads } from './useUploads'
import { formatBytes } from '../utils/format'

export function useDownloadsPage() {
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
    pauseUploadFlow,
    resumeUploadFlow,
    retryUploadFlow,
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
        options.push({ label: '暂停', key: 'pause' })
      }
      if (task.status === 'paused') {
        options.push({ label: '继续', key: 'resume' })
      }
      if (
        task.status === 'queued' ||
        task.status === 'hashing' ||
        task.status === 'uploading' ||
        task.status === 'paused'
      ) {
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

  function onCtxMenuSelect(key: string | number) {
    closeCtxMenu()
    const action = String(key)
    const task = ctxTarget.value

    switch (action) {
      case 'refresh':
        refreshAll()
        break
      case 'pause':
        if (!task) break
        if (isDownloadTask(task)) void pauseDownloadFlow(task)
        else void pauseUploadFlow(task)
        break
      case 'resume':
        if (!task) break
        if (isDownloadTask(task)) void resumeDownloadFlow(task)
        else void resumeUploadFlow(task)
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
    openDownloadedFile,
    revealDownloadedFile,
    downloadStatusText,
    downloadPercent,
    uploads,
    cancelUploadFlow,
    pauseUploadFlow,
    resumeUploadFlow,
    retryUploadFlow,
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
    formatBytes
  }
}
