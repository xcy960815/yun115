import { open as openDialog, type OpenDialogOptions } from '@tauri-apps/plugin-dialog'
import { openPath, openUrl, revealItemInDir } from '@tauri-apps/plugin-opener'

export async function pickDialogPaths(options: OpenDialogOptions): Promise<string[] | null> {
  const result = await openDialog(options)
  if (result === null) return null
  return Array.isArray(result) ? result : [result]
}

export function openLocalPath(path: string): Promise<void> {
  return openPath(path)
}

export function revealLocalPath(path: string): Promise<void> {
  return revealItemInDir(path)
}

export function openExternalUrl(url: string): Promise<void> {
  return openUrl(url)
}
