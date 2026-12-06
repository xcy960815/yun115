import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import type { DesktopError, UnlistenFn } from './errors'

export interface ExpandedFile {
  path: string
  relativePath: string
  relativeDir: string
}

export interface ExpandLocalPathsResult {
  files: ExpandedFile[]
  folders: string[]
  truncated: boolean
  scannedDirs: number
  skipped: number
}

export type UploadStatus =
  'queued' | 'hashing' | 'uploading' | 'paused' | 'completed' | 'cancelled' | 'failed'

export interface UploadTaskView {
  id: string
  fileName: string
  relativePath: string
  localPath: string
  targetFolderId: string
  status: UploadStatus
  bytesDone: number
  bytesTotal: number
  speedBps: number
  createdAt: number
  instant: boolean
  error: DesktopError | null
}

export interface UploadEnqueueOutcome {
  path: string
  task: UploadTaskView | null
  error: DesktopError | null
}

export interface UploadItem {
  localPath: string
  relativeDir: string
  relativePath: string
}

export function expandUploadPaths(paths: string[]): Promise<ExpandLocalPathsResult> {
  return invoke<ExpandLocalPathsResult>('upload_expand_paths', { paths })
}

export function pickUploadFiles(): Promise<string[] | null> {
  return openDialog({
    multiple: true,
    directory: false,
    title: '选择要上传的文件'
  }).then((result) => {
    if (result === null) return null
    return Array.isArray(result) ? result : [result]
  })
}

export function pickUploadFolders(): Promise<string[] | null> {
  return openDialog({
    multiple: true,
    directory: true,
    title: '选择要上传的文件夹'
  }).then((result) => {
    if (result === null) return null
    return Array.isArray(result) ? result : [result]
  })
}

export function enqueueUploads(
  targetFolderId: string,
  items: UploadItem[],
  accountId: string
): Promise<UploadEnqueueOutcome[]> {
  return invoke<UploadEnqueueOutcome[]>('upload_enqueue', {
    targetFolderId,
    accountId,
    items
  })
}

export function fetchUploadSnapshot(accountId: string): Promise<UploadTaskView[]> {
  return invoke<UploadTaskView[]>('upload_snapshot', { accountId })
}

export function cancelUpload(taskId: string, accountId: string): Promise<UploadTaskView> {
  return invoke<UploadTaskView>('upload_cancel', { taskId, accountId })
}

export function pauseUpload(taskId: string, accountId: string): Promise<UploadTaskView> {
  return invoke<UploadTaskView>('upload_pause', { taskId, accountId })
}

export function resumeUpload(taskId: string, accountId: string): Promise<UploadTaskView> {
  return invoke<UploadTaskView>('upload_resume', { taskId, accountId })
}

export function retryUpload(taskId: string, accountId: string): Promise<UploadTaskView> {
  return invoke<UploadTaskView>('upload_retry', { taskId, accountId })
}

export function removeUploadTasks(taskIds: string[], accountId: string): Promise<string[]> {
  return invoke<string[]>('upload_remove_tasks', { taskIds, accountId })
}

export function clearCompletedUploads(accountId: string): Promise<string[]> {
  return invoke<string[]>('upload_clear_completed', { accountId })
}

export function pauseAllUploads(accountId: string): Promise<UploadTaskView[]> {
  return invoke<UploadTaskView[]>('upload_pause_all', { accountId })
}

export function startAllUploads(accountId: string): Promise<UploadTaskView[]> {
  return invoke<UploadTaskView[]>('upload_start_all', { accountId })
}

export function listenUploadProgress(
  onEvent: (task: UploadTaskView, accountId: string) => void
): Promise<UnlistenFn> {
  return listen<{ accountId: string; task: UploadTaskView }>('upload:progress', (event) =>
    onEvent(event.payload.task, event.payload.accountId)
  )
}
