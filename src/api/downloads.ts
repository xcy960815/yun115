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

export function startDownload(fileId: string, destination: string): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_file', { fileId, destination })
}

export function startBatchDownload(
  destinationDirectory: string,
  items: BatchDownloadItem[]
): Promise<BatchDownloadOutcome[]> {
  return invoke<BatchDownloadOutcome[]>('download_batch', {
    destinationDirectory,
    items
  })
}

export function pauseDownload(taskId: string): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_pause', { taskId })
}

export function resumeDownload(taskId: string): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_resume', { taskId })
}

export function cancelDownload(taskId: string): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_cancel', { taskId })
}

export function retryDownload(taskId: string): Promise<DownloadTaskView> {
  return invoke<DownloadTaskView>('download_retry', { taskId })
}

export function fetchDownloadSnapshot(): Promise<DownloadTaskView[]> {
  return invoke<DownloadTaskView[]>('download_snapshot')
}

export function listenDownloadProgress(
  onEvent: (task: DownloadTaskView) => void
): Promise<UnlistenFn> {
  return listen<DownloadTaskView>('download:progress', (event) => onEvent(event.payload))
}
