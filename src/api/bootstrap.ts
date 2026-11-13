import { invoke } from '@tauri-apps/api/core'

export interface Bootstrap {
  appVersion: string
  coreVersion: string
  authenticated: boolean
  activeAccountId: string | null
  downloadConcurrency: number
  downloadRateLimitKib: number
  closeToTray: boolean
}

export function appBootstrap(): Promise<Bootstrap> {
  return invoke<Bootstrap>('app_bootstrap')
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
