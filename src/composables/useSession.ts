import { computed, ref } from 'vue'
import {
  appBootstrap,
  cancelLogin,
  logout,
  pollLogin,
  saveAppId,
  startLogin,
  toDesktopError,
  type Bootstrap,
  type DesktopError,
  type LoginChallenge
} from '../api/desktop'
import { delay } from '../utils/format'

type LoginPhase = 'waiting' | 'scanned'
interface ActiveLogin extends LoginChallenge {
  status: LoginPhase
}

const bootstrapping = ref(true)
const bootstrap = ref<Bootstrap | null>(null)
const bootError = ref<DesktopError | null>(null)
const appIdInput = ref('')
const editingAppId = ref(false)
const savingAppId = ref(false)
const settingsError = ref<DesktopError | null>(null)

const login = ref<ActiveLogin | null>(null)
const loginStarting = ref(false)
const loginError = ref<DesktopError | null>(null)
let pollGeneration = 0

const PREVIEW_STORAGE_KEY = 'yun115.previewMode'

function readPreviewFlag(): boolean {
  try {
    return sessionStorage.getItem(PREVIEW_STORAGE_KEY) === '1'
  } catch {
    return false
  }
}

const previewMode = ref(readPreviewFlag())

function persistPreviewFlag(value: boolean) {
  try {
    if (value) sessionStorage.setItem(PREVIEW_STORAGE_KEY, '1')
    else sessionStorage.removeItem(PREVIEW_STORAGE_KEY)
  } catch {
    /* sessionStorage may be unavailable in some embeds */
  }
}

/** Optional hook so browser pages can reset local state on auth changes. */
let onAuthenticated: (() => void | Promise<void>) | null = null
let onUnauthenticated: (() => void) | null = null

export function setSessionHooks(hooks: {
  onAuthenticated?: (() => void | Promise<void>) | null
  onUnauthenticated?: (() => void) | null
}) {
  if ('onAuthenticated' in hooks) onAuthenticated = hooks.onAuthenticated ?? null
  if ('onUnauthenticated' in hooks) onUnauthenticated = hooks.onUnauthenticated ?? null
}

export function useSession() {
  const configured = computed(() => bootstrap.value?.appIdConfigured === true)
  const authenticated = computed(() => bootstrap.value?.authenticated === true)
  /** Shell (nav + pages) may be browsed in preview without app_id / login. */
  const shellReady = computed(() => authenticated.value || previewMode.value)
  const phaseTag = computed(() => {
    if (authenticated.value) return 'M4 · 已登录'
    if (previewMode.value) return 'M4 · 界面预览'
    if (configured.value) return 'M4 · 等待登录'
    return 'M4 · 首次设置'
  })
  const loginStatusText = computed(() => {
    if (!login.value) return ''
    return login.value.status === 'scanned' ? '已扫码，请在手机上确认' : '等待手机扫码'
  })

  function applyBootstrap(next: Bootstrap) {
    bootstrap.value = next
    appIdInput.value = next.appId
    if (next.authenticated) exitPreviewMode()
  }

  function enterPreviewMode() {
    previewMode.value = true
    persistPreviewFlag(true)
  }

  function exitPreviewMode() {
    previewMode.value = false
    persistPreviewFlag(false)
  }

  /** Real 115 / auth-gated ops: return an error while previewing or logged out. */
  function liveAccessError(): DesktopError | null {
    if (!configured.value) {
      return {
        code: 'APP_ID_REQUIRED',
        message: '请先在「设置」中填写 app_id，或返回首次设置完成配置。'
      }
    }
    if (!authenticated.value) {
      return {
        code: 'AUTH_REQUIRED',
        message: '请先登录后再执行此操作。'
      }
    }
    return null
  }

  async function loadBootstrap() {
    bootstrapping.value = true
    try {
      const next = await appBootstrap()
      applyBootstrap(next)
      bootError.value = null
      if (next.authenticated) {
        await onAuthenticated?.()
      } else {
        onUnauthenticated?.()
      }
    } catch (error) {
      bootError.value = toDesktopError(error)
    } finally {
      bootstrapping.value = false
    }
  }

  async function saveAppIdHandler() {
    const value = appIdInput.value.trim()
    if (!value) {
      settingsError.value = {
        code: 'INVALID_APP_ID',
        message: '请输入你自己的 app_id'
      }
      return
    }

    savingAppId.value = true
    settingsError.value = null
    try {
      const next = await saveAppId(value)
      applyBootstrap(next)
      editingAppId.value = false
      // Leave preview once a real app_id is saved; login gate takes over.
      exitPreviewMode()
      if (next.authenticated) {
        await onAuthenticated?.()
      } else {
        onUnauthenticated?.()
      }
    } catch (error) {
      settingsError.value = toDesktopError(error)
    } finally {
      savingAppId.value = false
    }
  }

  function beginAppIdEdit() {
    appIdInput.value = bootstrap.value?.appId ?? ''
    settingsError.value = null
    editingAppId.value = true
  }

  function cancelAppIdEdit() {
    editingAppId.value = false
    settingsError.value = null
    appIdInput.value = bootstrap.value?.appId ?? ''
  }

  async function startLoginFlow() {
    if (loginStarting.value || login.value) return
    loginStarting.value = true
    loginError.value = null
    try {
      const challenge = await startLogin()
      const generation = ++pollGeneration
      login.value = { ...challenge, status: 'waiting' }
      loginStarting.value = false
      void pollLoginLoop(challenge.loginId, generation)
    } catch (error) {
      loginStarting.value = false
      loginError.value = toDesktopError(error)
    }
  }

  async function pollLoginLoop(loginId: number, generation: number) {
    try {
      for (;;) {
        if (generation !== pollGeneration) return
        const status = await pollLogin(loginId)
        if (generation !== pollGeneration) return
        if (status === 'authenticated') {
          login.value = null
          await refreshAuthentication()
          return
        }
        if (login.value) login.value.status = status
        await delay(700)
      }
    } catch (error) {
      if (generation !== pollGeneration) return
      const normalized = toDesktopError(error)
      login.value = null
      if (normalized.code !== 'AUTH_CANCELLED') {
        loginError.value = normalized
        if (normalized.code === 'AUTH_EXPIRED' || normalized.code === 'AUTH_REQUIRED') {
          await refreshAuthenticationOnly()
        }
      }
    } finally {
      if (generation === pollGeneration) loginStarting.value = false
    }
  }

  function cancelLoginFlow() {
    pollGeneration += 1
    const active = login.value
    login.value = null
    loginStarting.value = false
    loginError.value = null
    if (active) {
      void cancelLogin(active.loginId).then(
        () => refreshAuthenticationOnly(),
        () => undefined
      )
    }
  }

  async function refreshAuthentication() {
    await refreshAuthenticationOnly()
    if (!authenticated.value) return
    await onAuthenticated?.()
  }

  async function refreshAuthenticationOnly() {
    try {
      const next = await appBootstrap()
      applyBootstrap(next)
      bootError.value = null
      if (!next.authenticated) onUnauthenticated?.()
    } catch (error) {
      bootError.value = toDesktopError(error)
    }
  }

  async function signOut() {
    cancelLoginFlow()
    try {
      applyBootstrap(await logout())
      onUnauthenticated?.()
    } catch (error) {
      bootError.value = toDesktopError(error)
    }
  }

  async function handleAuthError(error: DesktopError) {
    if (error.code === 'AUTH_EXPIRED' || error.code === 'AUTH_REQUIRED') {
      await refreshAuthenticationOnly()
    }
  }

  return {
    bootstrapping,
    bootstrap,
    bootError,
    appIdInput,
    editingAppId,
    savingAppId,
    settingsError,
    login,
    loginStarting,
    loginError,
    previewMode,
    configured,
    authenticated,
    shellReady,
    phaseTag,
    loginStatusText,
    applyBootstrap,
    loadBootstrap,
    saveAppIdHandler,
    beginAppIdEdit,
    cancelAppIdEdit,
    enterPreviewMode,
    exitPreviewMode,
    liveAccessError,
    startLoginFlow,
    cancelLoginFlow,
    refreshAuthentication,
    refreshAuthenticationOnly,
    signOut,
    handleAuthError
  }
}
