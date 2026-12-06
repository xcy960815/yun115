import { openPath, openUrl, revealItemInDir } from '@tauri-apps/plugin-opener'

export function openLocalPath(path: string): Promise<void> {
  return openPath(path)
}

export function revealLocalPath(path: string): Promise<void> {
  return revealItemInDir(path)
}

export function openExternalUrl(url: string): Promise<void> {
  return openUrl(url)
}
