import { invoke } from '@tauri-apps/api/core'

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

export function videoOpen(request: VideoOpenRequest, accountId: string): Promise<VideoOpenResult> {
  return invoke<VideoOpenResult>('video_open', { request, accountId })
}

export function videoSaveProgress(
  fileId: string,
  positionSeconds: number,
  watchEnd: boolean,
  accountId: string
): Promise<void> {
  return invoke<void>('video_save_progress', { fileId, positionSeconds, watchEnd, accountId })
}

export function videoClose(sessionId: string): Promise<void> {
  return invoke<void>('video_close', { sessionId })
}
