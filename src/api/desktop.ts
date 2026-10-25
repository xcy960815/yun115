import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { open as openDialog, save } from '@tauri-apps/plugin-dialog'
import { openPath, revealItemInDir } from '@tauri-apps/plugin-opener'

export type { UnlistenFn }

export interface Bootstrap {
  appVersion: string
  coreVersion: string
  appId: string
  appIdConfigured: boolean
  authenticated: boolean
  downloadConcurrency: number
  downloadRateLimitKib: number
  closeToTray: boolean
}

export interface LoginChallenge {
  loginId: number
  qrDataUrl: string
}

export type LoginStatus = 'waiting' | 'scanned' | 'authenticated'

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
}

export interface DesktopError {
  code: string
  message: string
}

function isDesktopError(value: unknown): value is DesktopError {
  if (typeof value !== 'object' || value === null) return false
  const candidate = value as { code?: unknown; message?: unknown }
  return typeof candidate.code === 'string' && typeof candidate.message === 'string'
}

export function toDesktopError(error: unknown): DesktopError {
  if (isDesktopError(error)) return error
  return { code: 'UNKNOWN', message: '操作失败，请稍后重试' }
}

export function appBootstrap(): Promise<Bootstrap> {
  return invoke<Bootstrap>('app_bootstrap')
}

export function saveAppId(appId: string): Promise<Bootstrap> {
  return invoke<Bootstrap>('save_app_id', { appId })
}

export function saveDownloadSettings(
  concurrency: number,
  rateLimitKib: number,
  closeToTray: boolean
): Promise<Bootstrap> {
  return invoke<Bootstrap>('save_download_settings', {
    concurrency,
    rateLimitKib,
    closeToTray
  })
}

export function startLogin(): Promise<LoginChallenge> {
  return invoke<LoginChallenge>('start_login')
}

export function pollLogin(loginId: number): Promise<LoginStatus> {
  return invoke<LoginStatus>('poll_login', { loginId })
}

export function cancelLogin(loginId: number): Promise<void> {
  return invoke<void>('cancel_login', { loginId })
}

export function logout(): Promise<Bootstrap> {
  return invoke<Bootstrap>('logout')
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

export interface FolderPlanFile {
  fileId: string
  name: string
  relativePath: string
}

export interface FolderDownloadPlan {
  files: FolderPlanFile[]
  truncated: boolean
}

export function planFolderDownload(folderId: string): Promise<FolderDownloadPlan> {
  return invoke<FolderDownloadPlan>('plan_folder_download', { folderId })
}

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

export interface BatchDownloadItem {
  fileId: string
  relativePath: string
}

export interface BatchDownloadOutcome {
  relativePath: string
  task: DownloadTaskView | null
  error: DesktopError | null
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

export function openLocalPath(path: string): Promise<void> {
  return openPath(path)
}

export function revealLocalPath(path: string): Promise<void> {
  return revealItemInDir(path)
}

export function listenDownloadProgress(
  onEvent: (task: DownloadTaskView) => void
): Promise<UnlistenFn> {
  return listen<DownloadTaskView>('download:progress', (event) => onEvent(event.payload))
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

export interface UserInfo {
  userId: string
  userName: string | null
  spaceUsed: number | null
  spaceTotal: number | null
  vipLevelName: string | null
}

export function fetchUserInfo(): Promise<UserInfo> {
  return invoke<UserInfo>('user_info')
}

export type OfflineClearFlag =
  'done' | 'all' | 'failed' | 'inProgress' | 'doneWithFile' | 'allWithFile'

export interface OfflineTask {
  infoHash: string
  name: string
  size: number
  percentDone: number
  /** -1 失败；0 分配中；1 下载中；2 成功 */
  status: number
  url: string
  addTime: number | null
  lastUpdate: number | null
  fileId: string | null
  wpPathId: string | null
}

export interface OfflineTaskPage {
  page: number
  pageCount: number
  count: number
  tasks: OfflineTask[]
  hasMore: boolean
}

export interface OfflineListQuery {
  page: number
}

export interface OfflineQuota {
  count: number
  used: number
  surplus: number | null
}

export interface AddOfflineUrlOutcome {
  url: string
  ok: boolean
  infoHash: string | null
}

export interface AddOfflineUrlsResult {
  outcomes: AddOfflineUrlOutcome[]
}

export function listOfflineTasks(query: OfflineListQuery): Promise<OfflineTaskPage> {
  return invoke<OfflineTaskPage>('list_offline_tasks', { query })
}

export function fetchOfflineQuota(): Promise<OfflineQuota> {
  return invoke<OfflineQuota>('offline_quota')
}

export function addOfflineUrls(urls: string[], wpPathId?: string): Promise<AddOfflineUrlsResult> {
  return invoke<AddOfflineUrlsResult>('add_offline_urls', {
    request: {
      urls,
      wpPathId: wpPathId ?? null
    }
  })
}

export function deleteOfflineTask(infoHash: string, deleteSourceFile: boolean): Promise<void> {
  return invoke<void>('delete_offline_task', {
    request: { infoHash, deleteSourceFile }
  })
}

export function clearOfflineTasks(flag: OfflineClearFlag): Promise<void> {
  return invoke<void>('clear_offline_tasks', { flag })
}

export interface AddOfflineBtResult {
  infoHash: string
  torrentName: string
  fileCount: number
  fileSize: number
}

export interface TorrentFileEntry {
  index: number
  path: string
  size: number
  selected: boolean
}

export interface TorrentPreview {
  infoHash: string
  torrentName: string
  fileCount: number
  fileSize: number
  files: TorrentFileEntry[]
}

export interface PreviewOfflineTorrentLocalResult {
  sessionId: string
  path: string
  preview: TorrentPreview
}

export interface AddOfflineTorrentLocalOutcome {
  path: string
  ok: boolean
  result: AddOfflineBtResult | null
  error: DesktopError | null
}

export function addOfflineBt(
  torrentFileId: string,
  wpPathId?: string,
  wanted?: number[]
): Promise<AddOfflineBtResult> {
  return invoke<AddOfflineBtResult>('add_offline_bt', {
    request: {
      torrentFileId,
      wpPathId: wpPathId ?? null,
      wanted: wanted ?? null
    }
  })
}

export function previewOfflineBt(torrentFileId: string): Promise<TorrentPreview> {
  return invoke<TorrentPreview>('preview_offline_bt', {
    request: { torrentFileId }
  })
}

export function previewOfflineTorrentLocal(
  localPath: string,
  wpPathId?: string
): Promise<PreviewOfflineTorrentLocalResult> {
  return invoke<PreviewOfflineTorrentLocalResult>('preview_offline_torrent_local', {
    request: {
      localPath,
      wpPathId: wpPathId ?? null
    }
  })
}

export function confirmOfflineTorrentLocal(
  sessionId: string,
  wanted?: number[]
): Promise<AddOfflineTorrentLocalOutcome> {
  return invoke<AddOfflineTorrentLocalOutcome>('confirm_offline_torrent_local', {
    request: {
      sessionId,
      wanted: wanted ?? null
    }
  })
}

export function cancelOfflineTorrentPreview(): Promise<void> {
  return invoke<void>('cancel_offline_torrent_preview')
}

export function addOfflineTorrentLocal(
  localPath: string,
  wpPathId?: string,
  wanted?: number[]
): Promise<AddOfflineTorrentLocalOutcome> {
  return invoke<AddOfflineTorrentLocalOutcome>('add_offline_torrent_local', {
    request: {
      localPath,
      wpPathId: wpPathId ?? null,
      wanted: wanted ?? null
    }
  })
}

export function pickTorrentFiles(): Promise<string[] | null> {
  return openDialog({
    multiple: false,
    directory: false,
    title: '选择种子文件',
    filters: [{ name: 'Torrent', extensions: ['torrent'] }]
  }).then((result) => {
    if (result === null) return null
    return Array.isArray(result) ? result : [result]
  })
}

export function pickOfflineLinkFile(): Promise<string | null> {
  return openDialog({
    multiple: false,
    directory: false,
    title: '选择链接列表 TXT',
    filters: [{ name: 'Text', extensions: ['txt'] }]
  }).then((result) => {
    if (result === null) return null
    return Array.isArray(result) ? (result[0] ?? null) : result
  })
}

export function readLocalTextFile(path: string): Promise<string> {
  return invoke<string>('read_local_text_file', { path })
}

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

export function expandUploadPaths(paths: string[]): Promise<ExpandLocalPathsResult> {
  return invoke<ExpandLocalPathsResult>('upload_expand_paths', { paths })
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

export interface UploadItem {
  localPath: string
  relativeDir: string
  relativePath: string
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

export interface ProxySubtitle {
  sid: string
  name: string
  url: string
  language: string | null
}

export interface VideoOpenResult {
  sessionId: string
  url: string
  definition: string
  definitions: string[]
  resumeSeconds: number | null
  subtitles: ProxySubtitle[]
}

export type VideoOpenRequest =
  { mode: 'transcode'; fileId: string; definition?: string } | { mode: 'source'; fileId: string }

export function videoOpen(request: VideoOpenRequest): Promise<VideoOpenResult> {
  return invoke<VideoOpenResult>('video_open', { request })
}

export function videoSaveProgress(
  fileId: string,
  positionSeconds: number,
  watchEnd: boolean
): Promise<void> {
  return invoke<void>('video_save_progress', { fileId, positionSeconds, watchEnd })
}

export function videoClose(sessionId: string): Promise<void> {
  return invoke<void>('video_close', { sessionId })
}
