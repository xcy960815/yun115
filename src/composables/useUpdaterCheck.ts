import { getVersion } from '@tauri-apps/api/app'
import { relaunch } from '@tauri-apps/plugin-process'
import { check, type Update } from '@tauri-apps/plugin-updater'
import { ref, type ComputedRef, type Ref } from 'vue'
import { dialog, message } from '../ui/naive'
import { useDownloads } from './useDownloads'
import { useUploads } from './useUploads'

export interface UpdateInfo {
  currentVersion: string
  latestVersion: string
  releaseUrl: string
  notes: string
  publishedAt: string
}

export type UpdateStage = 'idle' | 'downloading' | 'restarting'

const RELEASES_BASE = 'https://github.com/xcy960815/yun115/releases'
const CHECK_STARTUP_KEY = 'yun115.checkUpdatesOnStartup'
const IGNORED_VERSION_KEY = 'yun115.ignoredUpdateVersion'

function readStoredBool(key: string, fallback: boolean): boolean {
  if (typeof localStorage === 'undefined') return fallback
  const value = localStorage.getItem(key)
  if (value === 'true') return true
  if (value === 'false') return false
  return fallback
}

function readStoredString(key: string): string | null {
  if (typeof localStorage === 'undefined') return null
  const value = localStorage.getItem(key)
  return value && value.trim().length > 0 ? value : null
}

function readErrorMessage(error: unknown): string {
  if (error instanceof Error) return error.message
  if (typeof error === 'string') return error
  if (typeof error === 'object' && error !== null && 'message' in error) {
    return String(error.message)
  }
  return ''
}

/** Map updater plugin failures to a stable user-facing note. */
export function updaterUnavailableMessage(error: unknown): string {
  const raw = readErrorMessage(error).trim()
  const lower = raw.toLowerCase()
  const looksUnconfigured =
    !raw ||
    /endpoint|pubkey|public ?key|updater is disabled|no updater|__tauri|\bipc\b|plugin not|not allowed|command not found|webview/.test(
      lower
    )
  if (looksUnconfigured) {
    return '当前运行环境未启用桌面更新通道，请在打包后的桌面端中检查更新。'
  }
  if (/404|not found|could not fetch a valid release json|release/.test(lower)) {
    return '暂未找到已发布的在线更新版本（GitHub Releases 尚无 latest.json）。'
  }
  return raw
}

let pendingUpdate: Update | null = null

const checkingUpdate = ref(false)
const updateCheckNote = ref<string | null>(null)
const updateInfo = ref<UpdateInfo | null>(null)
const updateModalOpen = ref(false)
const updateBannerDismissed = ref(false)
const updateInstalling = ref(false)
const updateStage = ref<UpdateStage>('idle')
const updateProgress = ref<number | null>(null)
const checkUpdatesOnStartup = ref(readStoredBool(CHECK_STARTUP_KEY, true))
const ignoredUpdateVersion = ref<string | null>(readStoredString(IGNORED_VERSION_KEY))

async function confirmPauseActiveTransfers(activeCount: number): Promise<boolean> {
  return new Promise<boolean>((resolve) => {
    let settled = false
    const settle = (value: boolean) => {
      if (settled) return
      settled = true
      resolve(value)
    }
    dialog.warning({
      title: '安装更新并重启',
      content: `当前有 ${activeCount} 个传输任务正在进行，安装更新前会先暂停任务并重启应用，是否继续？`,
      positiveText: '暂停并更新',
      negativeText: '取消',
      maskClosable: false,
      onPositiveClick: () => settle(true),
      onNegativeClick: () => settle(false),
      onClose: () => settle(false)
    })
  })
}

export function useUpdaterCheck(appVersion?: Ref<string> | ComputedRef<string>) {
  async function resolveCurrentVersion(fallback?: string): Promise<string> {
    if (fallback) return fallback
    const fromRef = appVersion?.value?.trim()
    if (fromRef && fromRef !== '—') return fromRef
    try {
      return await getVersion()
    } catch {
      return ''
    }
  }

  async function checkForUpdates(options?: { silent?: boolean }) {
    const silent = options?.silent === true
    if (checkingUpdate.value || updateInstalling.value) return
    checkingUpdate.value = true
    if (!silent) updateCheckNote.value = null
    try {
      if (pendingUpdate !== null) {
        await pendingUpdate.close().catch(() => undefined)
        pendingUpdate = null
      }
      const update = await check()
      if (!update) {
        updateInfo.value = null
        if (!silent) {
          const current = await resolveCurrentVersion()
          const note = current ? `当前已是最新版本（v${current}）。` : '当前已是最新版本。'
          updateCheckNote.value = note
          message.success(note)
        }
        return
      }
      const latestVersion = update.version.replace(/^v/i, '')
      if (silent && ignoredUpdateVersion.value === latestVersion) {
        await update.close().catch(() => undefined)
        return
      }
      pendingUpdate = update
      const currentVersion = await resolveCurrentVersion(update.currentVersion)
      updateInfo.value = {
        currentVersion,
        latestVersion,
        releaseUrl: `${RELEASES_BASE}/tag/v${latestVersion}`,
        notes: update.body ?? '',
        publishedAt: update.date ?? ''
      }
      updateBannerDismissed.value = false
      const note = `发现新版本 v${latestVersion}（当前 v${currentVersion}）。`
      updateCheckNote.value = note
      if (!silent) updateModalOpen.value = true
    } catch (error) {
      if (!silent) {
        const note = updaterUnavailableMessage(error)
        updateCheckNote.value = note
        message.warning(note)
      }
    } finally {
      checkingUpdate.value = false
    }
  }

  async function installUpdate() {
    if (updateInstalling.value || pendingUpdate === null || updateInfo.value === null) return
    const { downloads, pauseAllDownloadsFlow } = useDownloads()
    const { uploads, pauseAllUploadsFlow } = useUploads()
    const activeCount =
      downloads.value.filter((task) => task.status === 'queued' || task.status === 'downloading')
        .length +
      uploads.value.filter(
        (task) =>
          task.status === 'queued' || task.status === 'hashing' || task.status === 'uploading'
      ).length
    if (activeCount > 0) {
      const confirmed = await confirmPauseActiveTransfers(activeCount)
      if (!confirmed) return
      await Promise.allSettled([pauseAllDownloadsFlow(), pauseAllUploadsFlow()])
    }

    updateInstalling.value = true
    updateStage.value = 'downloading'
    updateProgress.value = 0
    updateModalOpen.value = true

    let downloaded = 0
    let total: number | null = null
    try {
      await pendingUpdate.downloadAndInstall((event) => {
        switch (event.event) {
          case 'Started':
            total = event.data.contentLength ?? null
            updateProgress.value = total !== null && total > 0 ? 0 : null
            break
          case 'Progress':
            downloaded += event.data.chunkLength
            if (total !== null && total > 0) {
              updateProgress.value = Math.min(100, Math.round((downloaded / total) * 100))
            }
            break
          case 'Finished':
            updateProgress.value = 100
            updateStage.value = 'restarting'
            break
        }
      })
      pendingUpdate = null
      updateStage.value = 'restarting'
      await relaunch()
    } catch (error) {
      updateInstalling.value = false
      updateStage.value = 'idle'
      updateProgress.value = null
      const note = `安装更新失败：${readErrorMessage(error) || '请稍后重试'}`
      updateCheckNote.value = note
      message.error(note)
    }
  }

  function setUpdateModalOpen(open: boolean) {
    if (updateInstalling.value && !open) return
    updateModalOpen.value = open
  }

  function dismissUpdateBanner() {
    updateBannerDismissed.value = true
    if (!updateInstalling.value) updateModalOpen.value = false
  }

  function ignoreUpdateVersion(version: string) {
    ignoredUpdateVersion.value = version
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(IGNORED_VERSION_KEY, version)
    }
    updateBannerDismissed.value = true
    if (!updateInstalling.value) updateModalOpen.value = false
  }

  function setCheckUpdatesOnStartup(enabled: boolean) {
    checkUpdatesOnStartup.value = enabled
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(CHECK_STARTUP_KEY, String(enabled))
    }
  }

  return {
    checkingUpdate,
    updateCheckNote,
    updateInfo,
    updateModalOpen,
    updateBannerDismissed,
    updateInstalling,
    updateStage,
    updateProgress,
    checkUpdatesOnStartup,
    checkForUpdates,
    installUpdate,
    setUpdateModalOpen,
    dismissUpdateBanner,
    ignoreUpdateVersion,
    setCheckUpdatesOnStartup
  }
}
