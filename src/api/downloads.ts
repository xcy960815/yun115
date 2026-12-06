import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open as openDialog, save } from '@tauri-apps/plugin-dialog'
import type { DesktopError, UnlistenFn } from './errors'

export type DownloadStatus =
  'queued' | 'downloading' | 'paused' | 'completed' | 'cancelled' | 'failed'

export interface DownloadTaskView {
  id: string
  fileId: string
  fileName: string
  destination: string
  status: DownloadStatus
  bytesDone: number
  bytesTotal: number
  speedBps: number
  createdAt: number
  error: DesktopError | null
}

export interface BatchDownloadItem {
  fileId: string
  relativePath: string
}

export interface BatchDownloadOutcome {
  relativePath: string
  task: DownloadTaskView | null
  error: DesktopError | null
}

export function pickSaveDestination(defaultPath: string): Promise<string | null> {
  return save({ defaultPath })
}

export function pickDownloadDirectory(): Promise<string | null> {
  return openDialog({
    directory: true,
    multiple: false,
    title: '选择下载保存位置'
  })
}

export function startDownload(
  fileId: string,
  destination: string,
  accountId: string
): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_file', { fileId, destination, accountId })
}

export function startBatchDownload(
  destinationDirectory: string,
  items: BatchDownloadItem[],
  accountId: string
): Promise<BatchDownloadOutcome[]> {
  return invoke<BatchDownloadOutcome[]>('download_batch', {
    destinationDirectory,
    accountId,
    items
  })
}

export function pauseDownload(taskId: string, accountId: string): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_pause', { taskId, accountId })
}

export function resumeDownload(taskId: string, accountId: string): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_resume', { taskId, accountId })
}

export function cancelDownload(taskId: string, accountId: string): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_cancel', { taskId, accountId })
}

export function retryDownload(taskId: string, accountId: string): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_retry', { taskId, accountId })
}

export function fetchDownloadSnapshot(accountId: string): Promise<DownloadTaskView[]> {
  return invoke<DownloadTaskView[]>('download_snapshot', { accountId })
}

export function removeDownloadTasks(
  taskIds: string[],
  deleteFile: boolean,
  accountId: string
): Promise<string[]> {
  return invoke<string[]>('download_remove_tasks', { taskIds, deleteFile, accountId })
}

export function clearCompletedDownloads(accountId: string): Promise<string[]> {
  return invoke<string[]>('download_clear_completed', { accountId })
}

export function pauseAllDownloads(accountId: string): Promise<DownloadTaskView[]> {
  return invoke<DownloadTaskView[]>('download_pause_all', { accountId })
}

export function startAllDownloads(accountId: string): Promise<DownloadTaskView[]> {
  return invoke<DownloadTaskView[]>('download_start_all', { accountId })
}

export function listenDownloadProgress(
  onEvent: (task: DownloadTaskView, accountId: string) => void
): Promise<UnlistenFn> {
  return listen<{ accountId: string; task: DownloadTaskView }>('download:progress', (event) =>
    onEvent(event.payload.task, event.payload.accountId)
  )
}
