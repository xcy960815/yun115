import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { fetchUserInfo, toDesktopError, type DesktopError, type UserInfo } from '../api'
import { useDownloads } from './useDownloads'
import { useSession } from './useSession'
import { useSettingsSearch } from './useSettingsSearch'
import { useUpdaterCheck } from './useUpdaterCheck'
import { formatBytes } from '../utils/format'

export function useSettingsPage() {
  type SettingsTab = 'account' | 'transfer'

  const {
    bootstrap,
    savedAccounts,
    accountsLoading,
    accountsError,
    switchingAccountId,
    loadSavedAccounts,
    switchSavedAccount,
    authenticated,
    liveAccessError,
    handleAuthError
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

  const activeTab = ref<SettingsTab>('account')
  const { settingsSearchQuery, clearSettingsSearch } = useSettingsSearch()
  const searching = computed(() => settingsSearchQuery.value.trim().length > 0)
  const tabTitle = computed(() => {
    if (searching.value) return '搜索结果'
    if (activeTab.value === 'transfer') return '传输设置'
    return '账号'
  })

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

  const {
    checkingUpdate,
    updateCheckNote,
    updateInfo,
    updateInstalling,
    checkUpdatesOnStartup,
    checkForUpdates,
    setUpdateModalOpen,
    setCheckUpdatesOnStartup
  } = useUpdaterCheck(appVersionLabel)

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
    transfer: '传输设置'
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

  const updateSearchEntries: SettingsSearchEntry[] = [
    {
      id: 'account-update',
      tab: 'account',
      title: '检查更新',
      description: '通过 GitHub Releases 检查并安装经过签名的在线更新。',
      keywords: ['更新', '检查更新', '版本', '自动更新', 'updater', '升级', '应用更新']
    },
    {
      id: 'account-auto-update',
      tab: 'account',
      title: '启动时自动检查更新',
      description: '启动客户端后在后台自动检查 GitHub Releases 是否有新版本。',
      keywords: ['自动更新', '启动检查', '更新', '版本', '检查更新']
    }
  ]

  const accountSearchEntries = computed<SettingsSearchEntry[]>(() => {
    const status = accountStatusEntry.value
    const base = status ? [status, ...userSearchEntries.value] : [...userSearchEntries.value]
    return [
      ...base,
      {
        id: 'saved-accounts',
        tab: 'account',
        title: '已保存账号',
        description: '添加账号、查看登录状态和切换账号。',
        keywords: ['多账号', '列表', '切换', '添加', '保存', '登录']
      },
      ...updateSearchEntries
    ]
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

  const allSearchEntries = computed<SettingsSearchEntry[]>(() => [
    ...accountSearchEntries.value,
    ...transferSearchEntries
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

  onBeforeUnmount(() => {
    userInfoRequest += 1
    clearSettingsSearch()
  })

  onMounted(() => {
    void loadDownloadSettings()
    void loadSavedAccounts()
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
      void loadSavedAccounts()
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
    savedAccounts,
    accountsLoading,
    accountsError,
    switchingAccountId,
    loadSavedAccounts,
    switchSavedAccount,
    loadUserInfo,
    authenticated,
    downloadConcurrencyInput,
    downloadRateLimitInput,
    closeToTrayInput,
    savingDownloadSettings,
    downloadSettingsError,
    saveDownloadSettingsFlow,
    clearSettingsSearch,
    checkingUpdate,
    updateCheckNote,
    updateInfo,
    updateInstalling,
    checkUpdatesOnStartup,
    checkForUpdates,
    setUpdateModalOpen,
    setCheckUpdatesOnStartup,
    router,
    activeTab,
    searching,
    tabTitle,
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
