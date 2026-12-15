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
  type UploadTaskView
} from '../api'
import { createTransferStore, taskPercent } from './createTransferStore'

const store = createTransferStore<UploadTaskView>({
  fetchSnapshot: fetchUploadSnapshot,
  listenProgress: listenUploadProgress,
  cancelTask: cancelUpload,
  pauseTask: pauseUpload,
  resumeTask: resumeUpload,
  retryTask: retryUpload,
  clearCompleted: clearCompletedUploads,
  pauseAll: pauseAllUploads,
  startAll: startAllUploads
})

export function useUploads() {
  const base = store.useStore()

  function removeUploadTasksFlow(taskIds: string[]): Promise<string[]> {
    if (taskIds.length === 0) return Promise.resolve([])
    return base.runRemove((accountId) => removeUploadTasks(taskIds, accountId))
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

  return {
    uploads: base.tasks,
    uploadError: base.error,
    uploadStartError: base.startError,
    mergeUploadView: base.mergeView,
    initUploads: base.init,
    disposeUploads: base.dispose,
    syncUploadSnapshot: base.syncSnapshot,
    cancelUploadFlow: base.cancelFlow,
    pauseUploadFlow: base.pauseFlow,
    resumeUploadFlow: base.resumeFlow,
    retryUploadFlow: base.retryFlow,
    revealUploadedFile: (task: UploadTaskView) =>
      base.runLocalAction(() => revealLocalPath(task.localPath)),
    removeUploadTasksFlow,
    clearCompletedUploadsFlow: base.clearCompletedFlow,
    pauseAllUploadsFlow: base.pauseAllFlow,
    startAllUploadsFlow: base.startAllFlow,
    uploadStatusText,
    uploadPercent: taskPercent
  }
}

/** Call once from App shell so the progress listener outlives route changes. */
export function useUploadListenerLifecycle() {
  const { init } = store.useListenerLifecycle()
  return { initUploads: init }
}
