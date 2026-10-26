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

export type UploadStatus = 'queued' | 'hashing' | 'uploading' | 'completed' | 'cancelled' | 'failed'

export interface UploadTaskView {
  id: string
  fileName: string
  relativePath: string
  localPath: string
  targetFolderId: string
  status: UploadStatus
  bytesDone: number
  bytesTotal: number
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

export function enqueueUploads(
  targetFolderId: string,
  items: UploadItem[]
): Promise<UploadEnqueueOutcome[]> {
  return invoke<UploadEnqueueOutcome[]>('upload_enqueue', {
    targetFolderId,
    items
  })
}

export function fetchUploadSnapshot(): Promise<UploadTaskView[]> {
  return invoke<UploadTaskView[]>('upload_snapshot')
}

export function cancelUpload(taskId: string): Promise<UploadTaskView> {
  return invoke<UploadTaskView>('upload_cancel', { taskId })
}

export function retryUpload(taskId: string): Promise<UploadTaskView> {
  return invoke<UploadTaskView>('upload_retry', { taskId })
}

export function listenUploadProgress(onEvent: (task: UploadTaskView) => void): Promise<UnlistenFn> {
  return listen<UploadTaskView>('upload:progress', (event) => onEvent(event.payload))
}
