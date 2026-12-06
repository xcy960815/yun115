import { invoke } from '@tauri-apps/api/core'
import type { DesktopError } from './errors'

export type FileOrder = 'file_name' | 'file_size' | 'user_utime'
export type FileFilter = 'all' | 'document' | 'image' | 'video' | 'starred'

export interface FilesQuery {
  folderId: string
  offset: number
  limit: number
  order: FileOrder
  ascending: boolean
  filter: FileFilter
}

/** 官方 `/open/ufile/search`。folderId 为空表示不传 cid（全盘）；否则限定目录。 */
export interface SearchQuery {
  keyword: string
  folderId?: string
  offset: number
  limit: number
  filter: FileFilter
}

export interface CloudFile {
  id: string
  name: string
  isDirectory: boolean
  size: number
  modifiedAt: number | null
  starred: boolean
  suffix: string
  isVideo: boolean
}

export interface CloudPath {
  id: string
  name: string
}

export interface CloudPage {
  files: CloudFile[]
  path: CloudPath[]
  count: number
  offset: number
  limit: number
  hasMore: boolean
}

export interface FileDetail {
  id: string
  name: string
  size: number | null
  isDirectory: boolean | null
}

/** 下载 URL query 解析后的限速数字；不含 URL / pick_code。 */
export interface DownloadSpeedInfo {
  singleSpeed: number
  taskThreads: number
  totalSpeed: number
  totalThreads: number
}

export interface FolderPlanFile {
  fileId: string
  name: string
  relativePath: string
}

export interface FolderDownloadPlan {
  files: FolderPlanFile[]
  truncated: boolean
}

export interface CreatedFolder {
  id: string
  name: string
}

export interface UpdatedFile {
  name: string
  starred: boolean
}

export interface ItemOutcome {
  id: string
  ok: boolean
  error: DesktopError | null
}

export interface BatchMutationResult {
  outcomes: ItemOutcome[]
  itemized: boolean
}

export interface RestoreAllRecycleResult extends BatchMutationResult {
  discovered: number
}

export interface RecycleItem {
  id: string
  name: string
  isDirectory: boolean
  size: number
  deletedAt: number | null
  parentName: string
  /** 原位置目录 ID（开放平台 `cid`）；缺失时不可跳转。 */
  parentId: string | null
  status: number
}

export interface RecyclePage {
  items: RecycleItem[]
  count: number
  offset: number
  limit: number
  hasMore: boolean
  passwordProtected: boolean
}

export interface RecycleQuery {
  offset: number
  limit: number
}

export function listFiles(query: FilesQuery): Promise<CloudPage> {
  return invoke<CloudPage>('list_files', { query })
}

export function searchFiles(query: SearchQuery): Promise<CloudPage> {
  return invoke<CloudPage>('search_files', {
    query: {
      keyword: query.keyword,
      folderId: query.folderId ?? '',
      offset: query.offset,
      limit: query.limit,
      filter: query.filter
    }
  })
}

export function getFileDetail(fileId: string): Promise<FileDetail> {
  return invoke<FileDetail>('file_detail', { fileId })
}

export function analyzeDownloadSpeed(fileId: string): Promise<DownloadSpeedInfo> {
  return invoke<DownloadSpeedInfo>('analyze_download_speed', { fileId })
}

export function planFolderDownload(folderId: string): Promise<FolderDownloadPlan> {
  return invoke<FolderDownloadPlan>('plan_folder_download', { folderId })
}

export function createFolder(parentId: string, name: string): Promise<CreatedFolder> {
  return invoke<CreatedFolder>('create_folder', { parentId, name })
}

export function renameFile(fileId: string, name: string): Promise<UpdatedFile> {
  return invoke<UpdatedFile>('rename_file', { fileId, name })
}

export function setStar(fileId: string, starred: boolean): Promise<UpdatedFile> {
  return invoke<UpdatedFile>('set_star', { fileId, starred })
}

export function moveFiles(fileIds: string[], targetFolderId: string): Promise<BatchMutationResult> {
  return invoke<BatchMutationResult>('move_files', { fileIds, targetFolderId })
}

export function copyFiles(
  fileIds: string[],
  targetFolderId: string,
  denyDuplicate: boolean
): Promise<BatchMutationResult> {
  return invoke<BatchMutationResult>('copy_files', {
    fileIds,
    targetFolderId,
    denyDuplicate
  })
}

export function deleteFiles(fileIds: string[], parentId: string): Promise<BatchMutationResult> {
  return invoke<BatchMutationResult>('delete_files', { fileIds, parentId })
}

export function listRecycle(query: RecycleQuery): Promise<RecyclePage> {
  return invoke<RecyclePage>('list_recycle', { query })
}

export function restoreRecycle(tids: string[]): Promise<BatchMutationResult> {
  return invoke<BatchMutationResult>('restore_recycle', { tids })
}

export function restoreAllRecycle(): Promise<RestoreAllRecycleResult> {
  return invoke<RestoreAllRecycleResult>('restore_all_recycle')
}

export function purgeRecycle(tids: string[]): Promise<BatchMutationResult> {
  return invoke<BatchMutationResult>('purge_recycle', { tids })
}

export function emptyRecycle(): Promise<void> {
  return invoke<void>('empty_recycle')
}
