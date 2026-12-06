import { invoke } from '@tauri-apps/api/core'
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog'
import type { DesktopError } from './errors'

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
  isDirectory: boolean | null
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

export type AddOfflineUrlStatus = 'added' | 'failed' | 'unconfirmed' | 'notSubmitted'

export interface AddOfflineUrlOutcome {
  url: string
  status: AddOfflineUrlStatus
  infoHash: string | null
}

export interface AddOfflineUrlsResult {
  outcomes: AddOfflineUrlOutcome[]
  error: DesktopError | null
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

export function pickExportCsvDestination(defaultName: string): Promise<string | null> {
  return saveDialog({
    defaultPath: defaultName,
    title: '保存导出链接',
    filters: [{ name: 'CSV', extensions: ['csv'] }]
  })
}

export function writeLocalTextFile(path: string, content: string): Promise<void> {
  return invoke<void>('write_local_text_file', { path, content })
}
