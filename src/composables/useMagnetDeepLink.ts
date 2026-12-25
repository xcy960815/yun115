import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { ref } from 'vue'
import { toDesktopError } from '../api'
import router from '../router'

/** 待填入云下载「添加链接」表单的 magnet 列表。 */
const pendingMagnetUrls = ref<string[]>([])

function normalizeMagnets(urls: unknown): string[] {
  if (!Array.isArray(urls)) return []
  const out: string[] = []
  for (const item of urls) {
    if (typeof item !== 'string') continue
    const trimmed = item.trim()
    if (!trimmed.toLowerCase().startsWith('magnet:')) continue
    if (trimmed.length > 4096) continue
    out.push(trimmed)
  }
  return out
}

export function usePendingMagnetUrls() {
  return { pendingMagnetUrls }
}

export function takePendingMagnetUrls(): string[] {
  const urls = pendingMagnetUrls.value
  pendingMagnetUrls.value = []
  return urls
}

function queueMagnetUrls(urls: unknown): void {
  const magnets = normalizeMagnets(urls)
  if (magnets.length === 0) return
  pendingMagnetUrls.value = magnets
  if (router.currentRoute.value.name !== 'cloud') {
    void router.push({ name: 'cloud' })
  }
}

/**
 * 订阅 Rust `offline:magnet` 事件，并取走冷启动缓存。
 * 浏览器/无 Tauri 环境跳过。
 */
export async function installMagnetDeepLinkListener(): Promise<() => void> {
  if (!isTauri()) return () => undefined
  let unlisten: (() => void) | undefined
  try {
    unlisten = await listen<string[]>('offline:magnet', (event) => {
      queueMagnetUrls(event.payload)
    })
  } catch (error) {
    const normalized = toDesktopError(error)
    console.warn('订阅磁力深链事件失败', normalized.code, normalized.message)
    return () => undefined
  }
  try {
    const cached = await invoke<string[]>('take_pending_magnets')
    queueMagnetUrls(cached)
  } catch (error) {
    const normalized = toDesktopError(error)
    console.warn('读取待处理磁力深链失败', normalized.code, normalized.message)
  }
  return () => {
    unlisten?.()
  }
}
