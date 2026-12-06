import { onUnmounted, ref, watch } from 'vue'
import {
  appBootstrap,
  cancelDownload,
  clearCompletedDownloads,
  fetchDownloadSnapshot,
  listenDownloadProgress,
  openLocalPath,
  pauseAllDownloads,
  pauseDownload,
  removeDownloadTasks,
  revealLocalPath,
  resumeDownload,
  retryDownload,
  saveDownloadSettings,
  startAllDownloads,
  toDesktopError,
  type DesktopError,
  type DownloadTaskView,
  type UnlistenFn
} from '../api'
import { useSession } from './useSession'

const downloads = ref<DownloadTaskView[]>([])
const downloadError = ref<DesktopError | null>(null)
const downloadStartError = ref<DesktopError | null>(null)
const savingPath = ref(false)

const downloadSettingsOpen = ref(false)
const downloadConcurrencyInput = ref(3)
const downloadRateLimitInput = ref(0)
const closeToTrayInput = ref(true)
const savingDownloadSettings = ref(false)
const downloadSettingsError = ref<DesktopError | null>(null)

let stopListening: UnlistenFn | null = null
let listenerStarted = false
let snapshotRequest = 0

export function useDownloads() {
  const { bootstrap, applyBootstrap, currentAccountId } = useSession()

  function mergeDownloadView(task: DownloadTaskView, accountId: string | null) {
    if (!accountId || accountId !== currentAccountId.value) return
    const index = downloads.value.findIndex((item) => item.id === task.id)
    if (index >= 0) {
      downloads.value.splice(index, 1, task)
    } else {
      downloads.value.push(task)
    }
  }

  async function initDownloads() {
    if (listenerStarted) return
    listenerStarted = true
    stopListening = await listenDownloadProgress(mergeDownloadView)
    await syncDownloadSnapshot()
  }

  function disposeDownloads() {
    stopListening?.()
    stopListening = null
    listenerStarted = false
  }

  async function syncDownloadSnapshot() {
    const accountId = currentAccountId.value
    const request = ++snapshotRequest
    downloadError.value = null
    if (!accountId) {
      downloads.value = []
      return
    }
    try {
      const snapshot = await fetchDownloadSnapshot(accountId)
      if (request === snapshotRequest && accountId === currentAccountId.value)
        downloads.value = snapshot
    } catch (error) {
      if (request === snapshotRequest && accountId === currentAccountId.value)
        downloadError.value = toDesktopError(error)
    }
  }

  function syncSettingsInputsFromBootstrap() {
    if (!bootstrap.value) return
    downloadConcurrencyInput.value = bootstrap.value.downloadConcurrency
    downloadRateLimitInput.value = bootstrap.value.downloadRateLimitKib
    closeToTrayInput.value = bootstrap.value.closeToTray
  }

  async function loadDownloadSettings() {
    downloadSettingsError.value = null
    const accountId = currentAccountId.value
    try {
      const next = await appBootstrap()
      if (accountId === currentAccountId.value) applyBootstrap(next)
      downloadConcurrencyInput.value = next.downloadConcurrency
      downloadRateLimitInput.value = next.downloadRateLimitKib
      closeToTrayInput.value = next.closeToTray
    } catch (error) {
      syncSettingsInputsFromBootstrap()
      downloadSettingsError.value = toDesktopError(error)
    }
  }

  async function toggleDownloadSettings() {
    downloadSettingsError.value = null
    const nextOpen = !downloadSettingsOpen.value
    downloadSettingsOpen.value = nextOpen
    if (!nextOpen) return
    await loadDownloadSettings()
  }

  function closeDownloadSettings() {
    downloadSettingsOpen.value = false
    downloadSettingsError.value = null
  }

  async function saveDownloadSettingsFlow() {
    const concurrency = Number(downloadConcurrencyInput.value)
    const rateLimitKib = Number(downloadRateLimitInput.value)
    if (!Number.isInteger(concurrency) || concurrency < 1 || concurrency > 5) {
      downloadSettingsError.value = {
        code: 'INVALID_DOWNLOAD_SETTINGS',
        message: '并发任务数需为 1–5 的整数'
      }
      return
    }
    if (
      !Number.isInteger(rateLimitKib) ||
      rateLimitKib < 0 ||
      (rateLimitKib !== 0 && (rateLimitKib < 128 || rateLimitKib > 1_048_576))
    ) {
      downloadSettingsError.value = {
        code: 'INVALID_DOWNLOAD_SETTINGS',
        message: '限速需填 0（不限速）或 128–1,048,576 KiB/s'
      }
      return
    }

    savingDownloadSettings.value = true
    downloadSettingsError.value = null
    const accountId = currentAccountId.value
    try {
      const next = await saveDownloadSettings(concurrency, rateLimitKib, closeToTrayInput.value)
      if (accountId === currentAccountId.value) applyBootstrap(next)
      downloadConcurrencyInput.value = next.downloadConcurrency
      downloadRateLimitInput.value = next.downloadRateLimitKib
      closeToTrayInput.value = next.closeToTray
      downloadSettingsOpen.value = false
    } catch (error) {
      downloadSettingsError.value = toDesktopError(error)
    } finally {
      savingDownloadSettings.value = false
    }
  }

  async function cancelDownloadFlow(task: DownloadTaskView) {
    const accountId = currentAccountId.value
    if (!accountId) return
    downloadError.value = null
    try {
      mergeDownloadView(await cancelDownload(task.id, accountId), accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) downloadError.value = toDesktopError(error)
    }
  }

  async function pauseDownloadFlow(task: DownloadTaskView) {
    const accountId = currentAccountId.value
    if (!accountId) return
    downloadError.value = null
    try {
      mergeDownloadView(await pauseDownload(task.id, accountId), accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) downloadError.value = toDesktopError(error)
    }
  }

  async function resumeDownloadFlow(task: DownloadTaskView) {
    const accountId = currentAccountId.value
    if (!accountId) return
    downloadError.value = null
    try {
      mergeDownloadView(await resumeDownload(task.id, accountId), accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) downloadError.value = toDesktopError(error)
    }
  }

  async function retryDownloadFlow(task: DownloadTaskView) {
    const accountId = currentAccountId.value
    if (!accountId) return
    downloadError.value = null
    try {
      mergeDownloadView(await retryDownload(task.id, accountId), accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) downloadError.value = toDesktopError(error)
    }
  }

  async function removeDownloadTasksFlow(
    taskIds: string[],
    deleteFile: boolean
  ): Promise<string[]> {
    if (taskIds.length === 0) return []
    const accountId = currentAccountId.value
    if (!accountId) return []
    downloadError.value = null
    try {
      const removed = await removeDownloadTasks(taskIds, deleteFile, accountId)
      if (accountId !== currentAccountId.value) return []
      downloads.value = downloads.value.filter((item) => !removed.includes(item.id))
      return removed
    } catch (error) {
      if (accountId === currentAccountId.value) downloadError.value = toDesktopError(error)
      return []
    }
  }

  async function clearCompletedDownloadsFlow(): Promise<string[]> {
    const accountId = currentAccountId.value
    if (!accountId) return []
    downloadError.value = null
    try {
      const removed = await clearCompletedDownloads(accountId)
      if (accountId !== currentAccountId.value) return []
      downloads.value = downloads.value.filter((item) => !removed.includes(item.id))
      return removed
    } catch (error) {
      if (accountId === currentAccountId.value) downloadError.value = toDesktopError(error)
      return []
    }
  }

  async function pauseAllDownloadsFlow() {
    const accountId = currentAccountId.value
    if (!accountId) return
    downloadError.value = null
    try {
      const items = await pauseAllDownloads(accountId)
      if (accountId !== currentAccountId.value) return
      for (const item of items) mergeDownloadView(item, accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) downloadError.value = toDesktopError(error)
    }
  }

  async function startAllDownloadsFlow() {
    const accountId = currentAccountId.value
    if (!accountId) return
    downloadError.value = null
    try {
      const items = await startAllDownloads(accountId)
      if (accountId !== currentAccountId.value) return
      for (const item of items) mergeDownloadView(item, accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) downloadError.value = toDesktopError(error)
    }
  }

  function clearDownloadError() {
    downloadError.value = null
  }

  async function openDownloadedFile(task: DownloadTaskView): Promise<boolean> {
    downloadError.value = null
    try {
      await openLocalPath(task.destination)
      return true
    } catch (error) {
      downloadError.value = toDesktopError(error)
      return false
    }
  }

  async function revealDownloadedFile(task: DownloadTaskView) {
    downloadError.value = null
    try {
      await revealLocalPath(task.destination)
    } catch (error) {
      downloadError.value = toDesktopError(error)
    }
  }

  function downloadStatusText(task: DownloadTaskView) {
    switch (task.status) {
      case 'queued':
        return '排队中'
      case 'downloading':
        return task.bytesTotal > 0 ? '下载中' : '准备中'
      case 'paused':
        return '已暂停'
      case 'completed':
        return '已完成'
      case 'cancelled':
        return '已取消'
      case 'failed':
        return '失败'
    }
  }

  function downloadPercent(task: DownloadTaskView) {
    if (task.bytesTotal === 0) return 0
    return Math.min(100, Math.round((task.bytesDone / task.bytesTotal) * 100))
  }

  return {
    downloads,
    downloadError,
    downloadStartError,
    savingPath,
    downloadSettingsOpen,
    downloadConcurrencyInput,
    downloadRateLimitInput,
    closeToTrayInput,
    savingDownloadSettings,
    downloadSettingsError,
    mergeDownloadView,
    initDownloads,
    disposeDownloads,
    syncDownloadSnapshot,
    syncSettingsInputsFromBootstrap,
    loadDownloadSettings,
    toggleDownloadSettings,
    closeDownloadSettings,
    saveDownloadSettingsFlow,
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
  }
}

/** Call once from App shell so the progress listener outlives route changes. */
export function useDownloadListenerLifecycle() {
  const { initDownloads, disposeDownloads, syncDownloadSnapshot } = useDownloads()
  const { currentAccountId } = useSession()
  watch(
    currentAccountId,
    () => {
      snapshotRequest += 1
      downloads.value = []
      savingPath.value = false
      downloadError.value = null
      downloadStartError.value = null
      void syncDownloadSnapshot()
    },
    { flush: 'sync' }
  )
  onUnmounted(() => {
    disposeDownloads()
  })
  return { initDownloads }
}
