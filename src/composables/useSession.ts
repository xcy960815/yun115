import { computed, ref } from 'vue'
import {
  appBootstrap,
  fetchSavedAccounts,
  switchAccount,
  type SavedAccount,
  cancelLogin,
  logout,
  pollLogin,
  startLogin,
  toDesktopError,
  type Bootstrap,
  type DesktopError,
  type LoginChallenge
} from '../api'
import { delay } from '../utils/format'

type LoginPhase = 'waiting' | 'scanned'
interface ActiveLogin extends LoginChallenge {
  status: LoginPhase
}

const bootstrapping = ref(true)
const bootstrap = ref<Bootstrap | null>(null)
const bootError = ref<DesktopError | null>(null)
const login = ref<ActiveLogin | null>(null)
const loginStarting = ref(false)
const loginError = ref<DesktopError | null>(null)
let pollGeneration = 0
let sessionGeneration = 0
let accountsRequest = 0
const savedAccounts = ref<SavedAccount[]>([])
const accountsLoading = ref(false)
const accountsError = ref<DesktopError | null>(null)
const switchingAccountId = ref<string | null>(null)
const signingOut = ref(false)
const loginCompleted = ref(0)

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
  const authenticated = computed(() => bootstrap.value?.authenticated === true)
  const currentAccountId = computed(() => bootstrap.value?.activeAccountId ?? null)
  const phaseTag = computed(() => (authenticated.value ? '已登录' : '未登录'))
  const loginStatusText = computed(() => {
    if (!login.value) return ''
    return login.value.status === 'scanned' ? '已扫码，请在手机上确认' : '等待手机扫码'
  })

  function applyBootstrap(next: Bootstrap) {
    const previous = bootstrap.value
    if (!previous) void loadSavedAccounts()
    savedAccounts.value = savedAccounts.value.map((account) => ({
      ...account,
      current: next.authenticated && account.id === next.activeAccountId,
      needsLogin:
        next.authenticated && next.activeAccountId === account.id
          ? false
          : account.needsLogin || (!next.authenticated && previous?.activeAccountId === account.id)
    }))
    bootstrap.value = next
  }

  /** 页面均可浏览，云端操作单独检查登录态。 */
  function liveAccessError(): DesktopError | null {
    if (switchingAccountId.value || signingOut.value) {
      return { code: 'ACCOUNT_CHANGING', message: '正在切换账号状态，请稍后重试。' }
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

  async function startLoginFlow() {
    if (loginStarting.value || login.value) return
    if (!bootstrap.value || switchingAccountId.value || signingOut.value) return
    const generation = ++pollGeneration
    loginStarting.value = true
    loginError.value = null
    try {
      const challenge = await startLogin()
      if (generation !== pollGeneration) {
        await cancelLogin(challenge.loginId)
        return
      }
      login.value = { ...challenge, status: 'waiting' }
      loginStarting.value = false
      void pollLoginLoop(challenge.loginId, generation)
    } catch (error) {
      if (generation !== pollGeneration) return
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
          sessionGeneration += 1
          await refreshAuthentication()
          await loadSavedAccounts()
          if (generation === pollGeneration && authenticated.value) loginCompleted.value += 1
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
    if (switchingAccountId.value || signingOut.value) return
    const generation = sessionGeneration
    try {
      const next = await appBootstrap()
      if (generation !== sessionGeneration || switchingAccountId.value || signingOut.value) return
      applyBootstrap(next)
      bootError.value = null
      if (!next.authenticated) onUnauthenticated?.()
    } catch (error) {
      if (generation === sessionGeneration) bootError.value = toDesktopError(error)
    }
  }

  async function signOut() {
    if (switchingAccountId.value || signingOut.value) return
    signingOut.value = true
    accountsError.value = null
    cancelLoginFlow()
    sessionGeneration += 1
    try {
      const next = await logout()
      signingOut.value = false
      applyBootstrap(next)
      onUnauthenticated?.()
      await loadSavedAccounts()
    } catch (error) {
      signingOut.value = false
      await refreshAuthenticationOnly()
      accountsError.value = toDesktopError(error)
    } finally {
      signingOut.value = false
    }
  }

  async function loadSavedAccounts() {
    const request = ++accountsRequest
    accountsLoading.value = true
    accountsError.value = null
    try {
      const result = await fetchSavedAccounts()
      if (request === accountsRequest) savedAccounts.value = result
    } catch (error) {
      if (request === accountsRequest) accountsError.value = toDesktopError(error)
    } finally {
      if (request === accountsRequest) accountsLoading.value = false
    }
  }

  async function switchSavedAccount(accountId: string) {
    if (switchingAccountId.value || signingOut.value || accountId === currentAccountId.value) return
    switchingAccountId.value = accountId
    accountsError.value = null
    cancelLoginFlow()
    sessionGeneration += 1
    try {
      const next = await switchAccount(accountId)
      switchingAccountId.value = null
      applyBootstrap(next)
      await onAuthenticated?.()
      await loadSavedAccounts()
    } catch (error) {
      switchingAccountId.value = null
      await loadSavedAccounts()
      accountsError.value = toDesktopError(error)
    } finally {
      if (switchingAccountId.value === accountId) switchingAccountId.value = null
    }
  }

  async function handleAuthError(error: DesktopError) {
    if (error.code === 'AUTH_EXPIRED' || error.code === 'AUTH_REQUIRED') {
      await refreshAuthenticationOnly()
    }
  }

  return {
    currentAccountId,
    signingOut,
    savedAccounts,
    accountsLoading,
    accountsError,
    switchingAccountId,
    loginCompleted,
    loadSavedAccounts,
    switchSavedAccount,
    bootstrapping,
    bootstrap,
    bootError,
    login,
    loginStarting,
    loginError,
    authenticated,
    phaseTag,
    loginStatusText,
    applyBootstrap,
    loadBootstrap,
    liveAccessError,
    startLoginFlow,
    cancelLoginFlow,
    refreshAuthentication,
    refreshAuthenticationOnly,
    signOut,
    handleAuthError
  }
}
