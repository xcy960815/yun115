import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { fetchUserInfo, toDesktopError, type DesktopError, type UserInfo } from '../api/desktop'
import { useDownloads } from './useDownloads'
import { useSession } from './useSession'
import { useSettingsSearch } from './useSettingsSearch'
import { useUpdaterCheck } from './useUpdaterCheck'
import { formatBytes } from '../utils/format'

export function useSettingsPage() {
  type SettingsTab = 'account' | 'transfer' | 'app'

  const {
    bootstrap,
    appIdInput,
    editingAppId,
    savingAppId,
    settingsError,
    configured,
    authenticated,
    liveAccessError,
    handleAuthError,
    beginAppIdEdit,
    cancelAppIdEdit,
    saveAppIdHandler
  } = useSession()
  const router = useRouter()

  const {
    downloadConcurrencyInput,
    downloadRateLimitInput,
    closeToTrayInput,
    savingDownloadSettings,
    downloadSettingsError,
    loadDownloadSettings,
    saveDownloadSettingsFlow
  } = useDownloads()

  const activeTab = ref<SettingsTab>(!configured.value || editingAppId.value ? 'app' : 'account')
  const { settingsSearchQuery, clearSettingsSearch } = useSettingsSearch()
  const searching = computed(() => settingsSearchQuery.value.trim().length > 0)
  const tabTitle = computed(() => {
    if (searching.value) return '搜索结果'
    if (activeTab.value === 'transfer') return '传输设置'
    if (activeTab.value === 'app') return '开放平台'
    return '账号'
  })

  const showAppIdForm = computed(() => !configured.value || editingAppId.value)

  const userInfo = ref<UserInfo | null>(null)
  const userInfoLoading = ref(false)
  const userInfoError = ref<DesktopError | null>(null)
  let userInfoRequest = 0

  const spaceLabel = computed(() => {
    const info = userInfo.value
    if (!info) return null
    if (info.spaceUsed === null || info.spaceTotal === null) return null
    return `${formatBytes(info.spaceUsed)} / ${formatBytes(info.spaceTotal)}`
  })

  const displayName = computed(() => {
    const info = userInfo.value
    if (!info) return null
    if (info.userName) return info.userName
    return null
  })

  const appVersionLabel = computed(() => bootstrap.value?.appVersion ?? '—')

  const { checkingUpdate, updateCheckNote, checkForUpdates } = useUpdaterCheck(appVersionLabel)

  // 搜索索引与下方实际渲染的设置行一一对应；新增、删除或改文案时同步维护。
  interface SettingsSearchEntry {
    id: string
    tab: SettingsTab
    title: string
    description: string
    keywords: string[]
  }

  const categoryLabels: Record<SettingsTab, string> = {
    account: '账号',
    transfer: '传输设置',
    app: '开放平台'
  }

  const accountStatusEntry = computed<SettingsSearchEntry | null>(() => {
    if (!authenticated.value) {
      return {
        id: 'account-login',
        tab: 'account',
        title: '未登录',
        description: '登录后可查看昵称、用户 ID、空间用量与会员等级。',
        keywords: ['账号', '登录', '未登录', '昵称', '用户 ID', '空间', '会员', '用户信息', '配置']
      }
    }
    if (userInfoError.value) {
      return {
        id: 'account-error',
        tab: 'account',
        title: '无法读取账号信息',
        description: '账号信息读取失败，可在账号页重试。',
        keywords: ['账号', '错误', '失败', '重试', '刷新', '用户信息']
      }
    }
    if (userInfoLoading.value && !userInfo.value) {
      return {
        id: 'account-loading',
        tab: 'account',
        title: '正在读取账号信息',
        description: '来自官方 Open API /open/user/info。',
        keywords: ['账号', '加载', '读取', '用户信息', 'open']
      }
    }
    if (!userInfo.value) {
      return {
        id: 'account-empty',
        tab: 'account',
        title: '暂无账号信息',
        description: '可以刷新后重试，或确认当前登录状态。',
        keywords: ['账号', '刷新', '用户信息', '登录']
      }
    }
    return null
  })

  const userSearchEntries = computed<SettingsSearchEntry[]>(() => {
    const info = userInfo.value
    if (!info || userInfoError.value) return []
    const entries: SettingsSearchEntry[] = []
    if (displayName.value) {
      entries.push({
        id: 'account-name',
        tab: 'account',
        title: '昵称',
        description: '账号显示名称。',
        keywords: ['昵称', '用户名', '名称', '账号']
      })
    }
    entries.push({
      id: 'account-user-id',
      tab: 'account',
      title: '用户 ID',
      description: '115 账号的唯一标识。',
      keywords: ['用户 ID', '用户ID', 'uid', '账号', 'id']
    })
    if (spaceLabel.value) {
      entries.push({
        id: 'account-space',
        tab: 'account',
        title: '已用 / 总空间',
        description: '官方接口返回的空间用量。',
        keywords: ['空间', '容量', '已用', '总空间', '存储']
      })
    }
    if (info.vipLevelName) {
      entries.push({
        id: 'account-vip',
        tab: 'account',
        title: '会员',
        description: '当前账号的会员等级。',
        keywords: ['会员', 'VIP', '等级']
      })
    }
    entries.push({
      id: 'account-source',
      tab: 'account',
      title: '数据来源',
      description: '官方 Open API /open/user/info，只读展示；未登录时不请求、不填充假数据。',
      keywords: ['数据来源', '接口', 'Open API', 'user info', '账号']
    })
    return entries
  })

  const updateSearchEntry: SettingsSearchEntry = {
    id: 'account-update',
    tab: 'account',
    title: '检查更新',
    description: '使用内置更新器检查是否有新版本；未配置更新端点或签名公钥时会给出说明。',
    keywords: ['更新', '检查更新', '版本', '自动更新', 'updater', '升级', '应用更新']
  }

  const accountSearchEntries = computed<SettingsSearchEntry[]>(() => {
    const status = accountStatusEntry.value
    const base = status ? [status, ...userSearchEntries.value] : [...userSearchEntries.value]
    return [...base, updateSearchEntry]
  })

  const transferSearchEntries: SettingsSearchEntry[] = [
    {
      id: 'transfer-concurrency',
      tab: 'transfer',
      title: '同时下载任务数',
      description: '并发范围 1–5，调整后立即生效。',
      keywords: ['下载', '上传', '并发', '任务', '同时', '传输']
    },
    {
      id: 'transfer-rate-limit',
      tab: 'transfer',
      title: '下载速度限制',
      description: '填 0 表示不限速，否则范围 128–1,048,576 KiB/s。',
      keywords: ['下载', '上传', '限速', '速度', '带宽', '传输']
    },
    {
      id: 'transfer-tray',
      tab: 'transfer',
      title: '关闭时最小化到托盘',
      description: '开启后点窗口关闭会隐藏到菜单栏托盘，可再次打开；关闭该选项则退出应用。',
      keywords: ['关闭', '托盘', '菜单栏', '退出', '窗口', '传输']
    },
    {
      id: 'transfer-save',
      tab: 'transfer',
      title: '保存设置',
      description: '设置立即生效并保存到本机。',
      keywords: ['保存', '设置', '应用', '传输']
    }
  ]

  const appSearchEntries = computed<SettingsSearchEntry[]>(() => {
    const appIdEntry: SettingsSearchEntry = {
      id: 'app-id',
      tab: 'app',
      title: 'app_id',
      description: '仅提交给 115 官方开放平台，用于扫码授权。不会写入任务文件或前端存储。',
      keywords: [
        'app_id',
        'appid',
        '应用ID',
        '开放平台',
        '应用',
        '扫码',
        '授权',
        '登录',
        '更换',
        '配置'
      ]
    }
    if (showAppIdForm.value) return [appIdEntry]
    return [
      appIdEntry,
      {
        id: 'app-auth',
        tab: 'app',
        title: '扫码授权',
        description:
          '授权后的 token 与刷新凭证只保存在 Rust 与系统钥匙串，页面只接收二维码图片和展示字段。',
        keywords: ['扫码', '授权', '二维码', 'token', '钥匙串', '登录', '开放平台']
      }
    ]
  })

  const allSearchEntries = computed<SettingsSearchEntry[]>(() => [
    ...accountSearchEntries.value,
    ...transferSearchEntries,
    ...appSearchEntries.value
  ])

  const searchResults = computed<SettingsSearchEntry[]>(() => {
    const terms = settingsSearchQuery.value.trim().toLowerCase().split(/\s+/).filter(Boolean)
    if (!terms.length) return []
    return allSearchEntries.value.filter((entry) => {
      const text = [entry.title, entry.description, ...entry.keywords].join(' ').toLowerCase()
      return terms.every((term) => text.includes(term))
    })
  })

  function openSearchResult(result: SettingsSearchEntry) {
    activeTab.value = result.tab
    clearSettingsSearch()
  }

  onBeforeUnmount(clearSettingsSearch)

  onMounted(() => {
    void loadDownloadSettings()
    if (authenticated.value) void loadUserInfo()
  })

  watch(authenticated, (value) => {
    if (value) {
      void loadUserInfo()
    } else {
      userInfoRequest += 1
      userInfo.value = null
      userInfoError.value = null
      userInfoLoading.value = false
    }
  })

  watch(editingAppId, (value) => {
    if (value) activeTab.value = 'app'
  })

  watch(configured, (value) => {
    if (!value) activeTab.value = 'app'
  })

  async function loadUserInfo() {
    const gate = liveAccessError()
    if (gate) {
      userInfo.value = null
      userInfoError.value = gate
      return
    }

    const request = ++userInfoRequest
    userInfoLoading.value = true
    userInfoError.value = null
    try {
      const next = await fetchUserInfo()
      if (request !== userInfoRequest) return
      userInfo.value = next
    } catch (error) {
      if (request !== userInfoRequest) return
      const normalized = toDesktopError(error)
      userInfo.value = null
      userInfoError.value = normalized
      await handleAuthError(normalized)
    } finally {
      if (request === userInfoRequest) userInfoLoading.value = false
    }
  }
  return {
    openSearchResult,
    loadUserInfo,
    bootstrap,
    appIdInput,
    savingAppId,
    settingsError,
    configured,
    authenticated,
    beginAppIdEdit,
    cancelAppIdEdit,
    saveAppIdHandler,
    downloadConcurrencyInput,
    downloadRateLimitInput,
    closeToTrayInput,
    savingDownloadSettings,
    downloadSettingsError,
    saveDownloadSettingsFlow,
    clearSettingsSearch,
    checkingUpdate,
    updateCheckNote,
    checkForUpdates,
    router,
    activeTab,
    searching,
    tabTitle,
    showAppIdForm,
    userInfo,
    userInfoLoading,
    userInfoError,
    spaceLabel,
    displayName,
    appVersionLabel,
    categoryLabels,
    searchResults
  }
}
