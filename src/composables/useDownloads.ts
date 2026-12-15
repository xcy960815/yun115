import { ref } from 'vue'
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
  type DownloadTaskView
} from '../api'
import { createTransferStore, taskPercent } from './createTransferStore'
import { useSession } from './useSession'

const savingPath = ref(false)
const downloadConcurrencyInput = ref(3)
const downloadRateLimitInput = ref(0)
const closeToTrayInput = ref(true)
const savingDownloadSettings = ref(false)
const downloadSettingsError = ref<DesktopError | null>(null)

const store = createTransferStore<DownloadTaskView>({
  fetchSnapshot: fetchDownloadSnapshot,
  listenProgress: listenDownloadProgress,
  cancelTask: cancelDownload,
  pauseTask: pauseDownload,
  resumeTask: resumeDownload,
  retryTask: retryDownload,
  clearCompleted: clearCompletedDownloads,
  pauseAll: pauseAllDownloads,
  startAll: startAllDownloads,
  onAccountReset: () => {
    savingPath.value = false
  }
})

export function useDownloads() {
  const { bootstrap, applyBootstrap, currentAccountId } = useSession()
  const base = store.useStore()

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
    } catch (error) {
      downloadSettingsError.value = toDesktopError(error)
    } finally {
      savingDownloadSettings.value = false
    }
  }

  function removeDownloadTasksFlow(taskIds: string[], deleteFile: boolean): Promise<string[]> {
    if (taskIds.length === 0) return Promise.resolve([])
    return base.runRemove((accountId) => removeDownloadTasks(taskIds, deleteFile, accountId))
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

  return {
    downloads: base.tasks,
    downloadError: base.error,
    downloadStartError: base.startError,
    savingPath,
    downloadConcurrencyInput,
    downloadRateLimitInput,
    closeToTrayInput,
    savingDownloadSettings,
    downloadSettingsError,
    mergeDownloadView: base.mergeView,
    initDownloads: base.init,
    disposeDownloads: base.dispose,
    syncDownloadSnapshot: base.syncSnapshot,
    loadDownloadSettings,
    saveDownloadSettingsFlow,
    cancelDownloadFlow: base.cancelFlow,
    pauseDownloadFlow: base.pauseFlow,
    resumeDownloadFlow: base.resumeFlow,
    retryDownloadFlow: base.retryFlow,
    removeDownloadTasksFlow,
    clearCompletedDownloadsFlow: base.clearCompletedFlow,
    pauseAllDownloadsFlow: base.pauseAllFlow,
    startAllDownloadsFlow: base.startAllFlow,
    clearDownloadError: () => {
      base.error.value = null
    },
    openDownloadedFile: (task: DownloadTaskView) =>
      base.runLocalAction(() => openLocalPath(task.destination)),
    revealDownloadedFile: (task: DownloadTaskView) =>
      base.runLocalAction(() => revealLocalPath(task.destination)),
    downloadStatusText,
    downloadPercent: taskPercent
  }
}

/** Call once from App shell so the progress listener outlives route changes. */
export function useDownloadListenerLifecycle() {
  const { init } = store.useListenerLifecycle()
  return { initDownloads: init }
}
