import { onUnmounted, ref } from 'vue'
import {
  cancelUpload,
  fetchUploadSnapshot,
  listenUploadProgress,
  retryUpload,
  toDesktopError,
  type DesktopError,
  type UploadTaskView,
  type UnlistenFn
} from '../api/desktop'

const uploads = ref<UploadTaskView[]>([])
const uploadError = ref<DesktopError | null>(null)
const uploadStartError = ref<DesktopError | null>(null)

let stopListening: UnlistenFn | null = null
let listenerStarted = false

export function useUploads() {
  function mergeUploadView(task: UploadTaskView) {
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
    try {
      uploads.value = await fetchUploadSnapshot()
    } catch (error) {
      uploadError.value = toDesktopError(error)
    }
  }

  function disposeUploads() {
    stopListening?.()
    stopListening = null
    listenerStarted = false
  }

  async function syncUploadSnapshot() {
    uploadError.value = null
    try {
      uploads.value = await fetchUploadSnapshot()
    } catch (error) {
      uploadError.value = toDesktopError(error)
    }
  }

  async function cancelUploadFlow(task: UploadTaskView) {
    uploadError.value = null
    try {
      mergeUploadView(await cancelUpload(task.id))
    } catch (error) {
      uploadError.value = toDesktopError(error)
    }
  }

  async function retryUploadFlow(task: UploadTaskView) {
    uploadError.value = null
    try {
      mergeUploadView(await retryUpload(task.id))
    } catch (error) {
      uploadError.value = toDesktopError(error)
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
    retryUploadFlow,
    uploadStatusText,
    uploadPercent
  }
}

/** Call once from App shell so the progress listener outlives route changes. */
export function useUploadListenerLifecycle() {
  const { initUploads, disposeUploads } = useUploads()
  onUnmounted(() => {
    disposeUploads()
  })
  return { initUploads }
}
