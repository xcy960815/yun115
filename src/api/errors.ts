import type { UnlistenFn } from '@tauri-apps/api/event'

export type { UnlistenFn }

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
