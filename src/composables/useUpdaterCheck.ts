import { check } from '@tauri-apps/plugin-updater'
import { ref, type Ref, type ComputedRef } from 'vue'
import { message } from '../ui/naive'

function readErrorMessage(error: unknown): string {
  if (error instanceof Error) return error.message
  if (typeof error === 'string') return error
  if (error && typeof error === 'object' && 'message' in error) {
    return String((error as { message: unknown }).message)
  }
  return ''
}

/** Map updater plugin failures to a stable user-facing note. */
export function updaterUnavailableMessage(error: unknown): string {
  const raw = readErrorMessage(error).trim()
  const lower = raw.toLowerCase()
  const looksUnconfigured =
    !raw ||
    /endpoint|pubkey|public ?key|updater is disabled|no updater|empty|not configured|__tauri|\bipc\b|plugin not|not allowed|command not found|webview/.test(
      lower
    )
  if (looksUnconfigured) {
    return '尚未配置更新端点或签名公钥，暂时无法检查更新。发布前需填写 endpoints 并配置可用公钥，详见 README。'
  }
  return raw
}

export function useUpdaterCheck(appVersion: Ref<string> | ComputedRef<string>) {
  const checkingUpdate = ref(false)
  const updateCheckNote = ref<string | null>(null)

  async function checkForUpdates() {
    if (checkingUpdate.value) return
    checkingUpdate.value = true
    updateCheckNote.value = null
    try {
      const update = await check()
      if (!update) {
        const note = `当前已是最新版本（v${appVersion.value}）。`
        updateCheckNote.value = note
        message.success(note)
        return
      }
      try {
        const note = `发现新版本 v${update.version}（当前 v${update.currentVersion}）。更新通道就绪后可在此安装。`
        updateCheckNote.value = note
        message.info(note)
      } finally {
        await update.close()
      }
    } catch (error) {
      const note = updaterUnavailableMessage(error)
      updateCheckNote.value = note
      message.warning(note)
    } finally {
      checkingUpdate.value = false
    }
  }

  return {
    checkingUpdate,
    updateCheckNote,
    checkForUpdates
  }
}
