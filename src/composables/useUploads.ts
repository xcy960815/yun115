import { onUnmounted, ref, watch } from 'vue'
import {
  cancelUpload,
  clearCompletedUploads,
  fetchUploadSnapshot,
  listenUploadProgress,
  pauseAllUploads,
  pauseUpload,
  removeUploadTasks,
  revealLocalPath,
  resumeUpload,
  retryUpload,
  startAllUploads,
  toDesktopError,
  type DesktopError,
  type UploadTaskView,
  type UnlistenFn
} from '../api'

import { useSession } from './useSession'

const uploads = ref<UploadTaskView[]>([])
const uploadError = ref<DesktopError | null>(null)
const uploadStartError = ref<DesktopError | null>(null)

let stopListening: UnlistenFn | null = null
let listenerStarted = false
let snapshotRequest = 0

export function useUploads() {
  const { currentAccountId } = useSession()
  function mergeUploadView(task: UploadTaskView, accountId: string | null) {
    if (!accountId || accountId !== currentAccountId.value) return
    const index = uploads.value.findIndex((item) => item.id === task.id)
    if (index >= 0) {
      uploads.value.splice(index, 1, task)
    } else {
      uploads.value.push(task)
    }
  }

  async function initUploads() {
    if (listenerStarted) return
    listenerStarted = true
    stopListening = await listenUploadProgress(mergeUploadView)
    await syncUploadSnapshot()
  }

  function disposeUploads() {
    stopListening?.()
    stopListening = null
    listenerStarted = false
  }

  async function syncUploadSnapshot() {
    const accountId = currentAccountId.value
    const request = ++snapshotRequest
    uploadError.value = null
    if (!accountId) {
      uploads.value = []
      return
    }
    try {
      const snapshot = await fetchUploadSnapshot(accountId)
      if (request === snapshotRequest && accountId === currentAccountId.value)
        uploads.value = snapshot
    } catch (error) {
      if (request === snapshotRequest && accountId === currentAccountId.value)
        uploadError.value = toDesktopError(error)
    }
  }

  async function cancelUploadFlow(task: UploadTaskView) {
    const accountId = currentAccountId.value
    if (!accountId) return
    uploadError.value = null
    try {
      mergeUploadView(await cancelUpload(task.id, accountId), accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) uploadError.value = toDesktopError(error)
    }
  }

  async function retryUploadFlow(task: UploadTaskView) {
    const accountId = currentAccountId.value
    if (!accountId) return
    uploadError.value = null
    try {
      mergeUploadView(await retryUpload(task.id, accountId), accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) uploadError.value = toDesktopError(error)
    }
  }

  async function pauseUploadFlow(task: UploadTaskView) {
    const accountId = currentAccountId.value
    if (!accountId) return
    uploadError.value = null
    try {
      mergeUploadView(await pauseUpload(task.id, accountId), accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) uploadError.value = toDesktopError(error)
    }
  }

  async function resumeUploadFlow(task: UploadTaskView) {
    const accountId = currentAccountId.value
    if (!accountId) return
    uploadError.value = null
    try {
      mergeUploadView(await resumeUpload(task.id, accountId), accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) uploadError.value = toDesktopError(error)
    }
  }

  async function revealUploadedFile(task: UploadTaskView) {
    uploadError.value = null
    try {
      await revealLocalPath(task.localPath)
    } catch (error) {
      uploadError.value = toDesktopError(error)
    }
  }

  async function removeUploadTasksFlow(taskIds: string[]): Promise<string[]> {
    if (taskIds.length === 0) return []
    const accountId = currentAccountId.value
    if (!accountId) return []
    uploadError.value = null
    try {
      const removed = await removeUploadTasks(taskIds, accountId)
      if (accountId !== currentAccountId.value) return []
      uploads.value = uploads.value.filter((item) => !removed.includes(item.id))
      return removed
    } catch (error) {
      if (accountId === currentAccountId.value) uploadError.value = toDesktopError(error)
      return []
    }
  }

  async function clearCompletedUploadsFlow(): Promise<string[]> {
    const accountId = currentAccountId.value
    if (!accountId) return []
    uploadError.value = null
    try {
      const removed = await clearCompletedUploads(accountId)
      if (accountId !== currentAccountId.value) return []
      uploads.value = uploads.value.filter((item) => !removed.includes(item.id))
      return removed
    } catch (error) {
      if (accountId === currentAccountId.value) uploadError.value = toDesktopError(error)
      return []
    }
  }

  async function pauseAllUploadsFlow() {
    const accountId = currentAccountId.value
    if (!accountId) return
    uploadError.value = null
    try {
      const items = await pauseAllUploads(accountId)
      if (accountId !== currentAccountId.value) return
      for (const item of items) mergeUploadView(item, accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) uploadError.value = toDesktopError(error)
    }
  }

  async function startAllUploadsFlow() {
    const accountId = currentAccountId.value
    if (!accountId) return
    uploadError.value = null
    try {
      const items = await startAllUploads(accountId)
      if (accountId !== currentAccountId.value) return
      for (const item of items) mergeUploadView(item, accountId)
    } catch (error) {
      if (accountId === currentAccountId.value) uploadError.value = toDesktopError(error)
    }
  }

  function uploadStatusText(task: UploadTaskView) {
    switch (task.status) {
      case 'queued':
        return '排队中'
      case 'hashing':
        return '准备中'
      case 'uploading':
        return task.instant ? '秒传' : '上传中'
      case 'paused':
        return '已暂停'
      case 'completed':
        return task.instant ? '秒传完成' : '已完成'
      case 'cancelled':
        return '已取消'
      case 'failed':
        return '失败'
    }
  }

  function uploadPercent(task: UploadTaskView) {
    if (task.bytesTotal === 0) return 0
    return Math.min(100, Math.round((task.bytesDone / task.bytesTotal) * 100))
  }

  return {
    uploads,
    uploadError,
    uploadStartError,
    mergeUploadView,
    initUploads,
    disposeUploads,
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
  }
}

/** Call once from App shell so the progress listener outlives route changes. */
export function useUploadListenerLifecycle() {
  const { initUploads, disposeUploads, syncUploadSnapshot } = useUploads()
  const { currentAccountId } = useSession()
  watch(
    currentAccountId,
    () => {
      snapshotRequest += 1
      uploads.value = []
      uploadError.value = null
      uploadStartError.value = null
      void syncUploadSnapshot()
    },
    { flush: 'sync' }
  )
  onUnmounted(() => {
    disposeUploads()
  })
  return { initUploads }
}
