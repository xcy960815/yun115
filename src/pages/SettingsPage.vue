<script setup lang="ts">
import { NButton, NInput, NInputNumber, NSpin, NSwitch } from 'naive-ui'
import { check } from '@tauri-apps/plugin-updater'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { fetchUserInfo, toDesktopError, type DesktopError, type UserInfo } from '../api/desktop'
import { useDownloads } from '../composables/useDownloads'
import { useSession } from '../composables/useSession'
import { useSettingsSearch } from '../composables/useSettingsSearch'
import { message } from '../ui/naive'
import { formatBytes } from '../utils/format'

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

const checkingUpdate = ref(false)
const updateCheckNote = ref<string | null>(null)
const appVersionLabel = computed(() => bootstrap.value?.appVersion ?? '—')

function updaterUnavailableMessage(error: unknown): string {
  const raw =
    error instanceof Error
      ? error.message
      : typeof error === 'string'
        ? error
        : error && typeof error === 'object' && 'message' in error
          ? String((error as { message: unknown }).message)
          : ''
  const lower = raw.toLowerCase()
  if (
    !raw.trim() ||
    lower.includes('endpoint') ||
    lower.includes('pubkey') ||
    lower.includes('public key') ||
    lower.includes('publickey') ||
    lower.includes('updater is disabled') ||
    lower.includes('no updater') ||
    lower.includes('empty') ||
    lower.includes('not configured') ||
    lower.includes('__tauri') ||
    lower.includes('ipc') ||
    lower.includes('plugin not') ||
    lower.includes('not allowed') ||
    lower.includes('command not found') ||
    lower.includes('webview')
  ) {
    return '尚未配置更新端点或签名公钥，暂时无法检查更新。发布前需填写 endpoints 并配置可用公钥，详见 README。'
  }
  return raw.trim()
}

async function checkForUpdates() {
  if (checkingUpdate.value) return
  checkingUpdate.value = true
  updateCheckNote.value = null
  try {
    const update = await check()
    if (!update) {
      const note = `当前已是最新版本（v${appVersionLabel.value}）。`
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
</script>

<template>
  <main class="files-page settings-page" :class="{ 'is-searching': searching }">
    <header v-if="!searching" class="settings-tabs" role="tablist" aria-label="设置分类">
      <button
        type="button"
        role="tab"
        class="settings-tab"
        :class="{ 'is-active': activeTab === 'account' }"
        :aria-selected="activeTab === 'account'"
        @click="activeTab = 'account'"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <circle cx="12" cy="8" r="3.2" stroke="currentColor" stroke-width="1.7" />
          <path
            d="M5.5 19c.8-3.2 3.3-5 6.5-5s5.7 1.8 6.5 5"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
          />
        </svg>
        账号
      </button>
      <button
        type="button"
        role="tab"
        class="settings-tab"
        :class="{ 'is-active': activeTab === 'transfer' }"
        :aria-selected="activeTab === 'transfer'"
        @click="activeTab = 'transfer'"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M8 4v16m0 0-3-3m3 3 3-3M16 20V4m0 0-3 3m3-3 3 3"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        传输设置
      </button>
      <button
        type="button"
        role="tab"
        class="settings-tab"
        :class="{ 'is-active': activeTab === 'app' }"
        :aria-selected="activeTab === 'app'"
        @click="activeTab = 'app'"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <circle cx="8.5" cy="15.5" r="3.5" stroke="currentColor" stroke-width="1.7" />
          <path
            d="M11 13 19 5m-3 0h3v3"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        开放平台
      </button>
    </header>

    <div class="files-title-row settings-title-row">
      <h1>{{ tabTitle }}</h1>
      <span v-if="searching" class="settings-search-count" aria-live="polite">
        {{ searchResults.length }} 个结果
      </span>
      <n-button
        v-else-if="activeTab === 'account' && authenticated"
        text
        type="primary"
        size="small"
        :loading="userInfoLoading"
        :disabled="userInfoLoading"
        @click="loadUserInfo"
      >
        {{ userInfoLoading ? '正在刷新…' : '刷新' }}
      </n-button>
    </div>

    <template v-if="searching">
      <div v-if="searchResults.length" class="settings-search-list">
        <button
          v-for="result in searchResults"
          :key="result.id"
          type="button"
          class="settings-search-result"
          @click="openSearchResult(result)"
        >
          <span class="settings-search-category">{{ categoryLabels[result.tab] }}</span>
          <span class="settings-search-copy">
            <strong>{{ result.title }}</strong>
            <span class="settings-search-description">{{ result.description }}</span>
          </span>
          <svg class="settings-search-chevron" viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="m9 6 6 6-6 6"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
      </div>

      <div v-else class="settings-list">
        <div class="settings-row settings-search-empty">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="10.5" cy="10.5" r="5.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="m15 15 4 4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>没有找到匹配的设置</strong>
            <p>试试「下载」「托盘」「账号」或「app_id」。</p>
          </div>
          <div class="settings-row-control">
            <n-button secondary size="small" @click="clearSettingsSearch">清除搜索</n-button>
          </div>
        </div>
      </div>
    </template>

    <template v-else-if="activeTab === 'account'">
      <div class="settings-list">
        <div v-if="!authenticated" class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="12" cy="8" r="3.2" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M5.5 19c.8-3.2 3.3-5 6.5-5s5.7 1.8 6.5 5"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>未登录</strong>
            <p>登录后可查看昵称、用户 ID、空间用量与会员等级。</p>
          </div>
          <div class="settings-row-control">
            <n-button
              v-if="configured"
              type="primary"
              size="small"
              @click="router.push({ name: 'login' })"
            >
              登录
            </n-button>
            <n-button v-else secondary size="small" @click="activeTab = 'app'">
              配置 app_id
            </n-button>
          </div>
        </div>

        <div v-else-if="userInfoError" class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="12" cy="12" r="8.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M12 7.5v5M12 16h.01"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>无法读取账号信息</strong>
            <p>{{ userInfoError.message }}</p>
          </div>
          <div class="settings-row-control">
            <n-button secondary size="small" @click="loadUserInfo">重试</n-button>
          </div>
        </div>

        <div v-else-if="userInfoLoading && !userInfo" class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="12" cy="8" r="3.2" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M5.5 19c.8-3.2 3.3-5 6.5-5s5.7 1.8 6.5 5"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>正在读取账号信息…</strong>
            <p>来自官方 Open API /open/user/info。</p>
          </div>
          <div class="settings-row-control">
            <n-spin size="small" />
          </div>
        </div>

        <template v-else-if="userInfo">
          <div v-if="displayName" class="settings-row">
            <span class="settings-row-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none">
                <circle cx="12" cy="8" r="3.2" stroke="currentColor" stroke-width="1.7" />
                <path
                  d="M5.5 19c.8-3.2 3.3-5 6.5-5s5.7 1.8 6.5 5"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linecap="round"
                />
              </svg>
            </span>
            <div class="settings-row-copy">
              <strong>昵称</strong>
              <p>账号显示名称。</p>
            </div>
            <div class="settings-row-control">
              <span class="settings-value">{{ displayName }}</span>
            </div>
          </div>

          <div class="settings-row">
            <span class="settings-row-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none">
                <rect
                  x="3.5"
                  y="5.5"
                  width="17"
                  height="13"
                  rx="2.5"
                  stroke="currentColor"
                  stroke-width="1.7"
                />
                <circle cx="9" cy="11" r="2" stroke="currentColor" stroke-width="1.5" />
                <path
                  d="M6 16c.6-1.4 1.6-2.1 3-2.1s2.4.7 3 2.1M14 10h4M14 14h3"
                  stroke="currentColor"
                  stroke-width="1.5"
                  stroke-linecap="round"
                />
              </svg>
            </span>
            <div class="settings-row-copy">
              <strong>用户 ID</strong>
              <p>115 账号的唯一标识。</p>
            </div>
            <div class="settings-row-control">
              <span class="settings-value settings-value--mono">{{ userInfo.userId }}</span>
            </div>
          </div>

          <div v-if="spaceLabel" class="settings-row">
            <span class="settings-row-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none">
                <ellipse cx="12" cy="6.5" rx="7" ry="3" stroke="currentColor" stroke-width="1.7" />
                <path
                  d="M5 6.5v11c0 1.7 3.1 3 7 3s7-1.3 7-3v-11M5 12c0 1.7 3.1 3 7 3s7-1.3 7-3"
                  stroke="currentColor"
                  stroke-width="1.7"
                />
              </svg>
            </span>
            <div class="settings-row-copy">
              <strong>已用 / 总空间</strong>
              <p>官方接口返回的空间用量。</p>
            </div>
            <div class="settings-row-control">
              <span class="settings-value">{{ spaceLabel }}</span>
            </div>
          </div>

          <div v-if="userInfo.vipLevelName" class="settings-row">
            <span class="settings-row-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none">
                <path
                  d="m4 7 4 4 4-6 4 6 4-4-1.5 11h-13L4 7Z"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linejoin="round"
                />
              </svg>
            </span>
            <div class="settings-row-copy">
              <strong>会员</strong>
              <p>当前账号的会员等级。</p>
            </div>
            <div class="settings-row-control">
              <span class="settings-value">{{ userInfo.vipLevelName }}</span>
            </div>
          </div>

          <div class="settings-row">
            <span class="settings-row-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none">
                <circle cx="12" cy="12" r="8.5" stroke="currentColor" stroke-width="1.7" />
                <path
                  d="M12 11v5M12 8h.01"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linecap="round"
                />
              </svg>
            </span>
            <div class="settings-row-copy">
              <strong>数据来源</strong>
              <p>
                官方 Open API <code>/open/user/info</code>，只读展示；未登录时不请求、不填充假数据。
              </p>
            </div>
          </div>
        </template>

        <div v-else class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="12" cy="12" r="8.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M12 11v5M12 8h.01"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>暂无账号信息</strong>
            <p>可以刷新后重试，或确认当前登录状态。</p>
          </div>
          <div class="settings-row-control">
            <n-button secondary size="small" @click="loadUserInfo">刷新</n-button>
          </div>
        </div>

        <div class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M12 4v4m0 8v4M4 12h4m8 0h4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
              <circle cx="12" cy="12" r="3.2" stroke="currentColor" stroke-width="1.7" />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>应用更新</strong>
            <p>
              当前版本 v{{
                appVersionLabel
              }}。使用内置更新器检查新版本；未配置更新端点或签名公钥时会提示原因。
            </p>
            <p v-if="updateCheckNote">{{ updateCheckNote }}</p>
          </div>
          <div class="settings-row-control">
            <n-button
              secondary
              size="small"
              :loading="checkingUpdate"
              :disabled="checkingUpdate"
              @click="checkForUpdates"
            >
              {{ checkingUpdate ? '正在检查…' : '检查更新' }}
            </n-button>
          </div>
        </div>
      </div>
    </template>

    <template v-else-if="activeTab === 'transfer'">
      <form class="settings-list" @submit.prevent="saveDownloadSettingsFlow">
        <div class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="m12 3 8 4.5-8 4.5-8-4.5L12 3Z"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
              <path
                d="m4 12 8 4.5 8-4.5M4 16.5 12 21l8-4.5"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>同时下载任务数</strong>
            <p>并发范围 1–5，调整后立即生效。</p>
          </div>
          <div class="settings-row-control">
            <n-input-number
              v-model:value="downloadConcurrencyInput"
              class="settings-number"
              :min="1"
              :max="5"
              :step="1"
              :disabled="savingDownloadSettings"
            />
          </div>
        </div>

        <div class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M5 18a8 8 0 1 1 14 0"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
              <path
                d="m12 14 4-4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
              <circle cx="12" cy="14" r="1" fill="currentColor" />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>下载速度限制</strong>
            <p>填 0 表示不限速，否则范围 128–1,048,576 KiB/s。</p>
          </div>
          <div class="settings-row-control">
            <n-input-number
              v-model:value="downloadRateLimitInput"
              class="settings-number"
              :min="0"
              :max="1048576"
              :step="1"
              :disabled="savingDownloadSettings"
            />
            <span class="settings-unit">KiB/s</span>
          </div>
        </div>

        <div class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M4 13h4l1.5 3h5L16 13h4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <path
                d="M6 5h12l2 8v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-5l2-8Z"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>关闭时最小化到托盘</strong>
            <p>开启后点窗口关闭会隐藏到菜单栏托盘，可再次打开；关闭该选项则退出应用。</p>
          </div>
          <div class="settings-row-control">
            <n-switch v-model:value="closeToTrayInput" :disabled="savingDownloadSettings" />
          </div>
        </div>

        <div class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M5 4h11l3 3v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
              <path
                d="M8 4v5h7V4M8 20v-6h8v6"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>保存设置</strong>
            <p>设置立即生效并保存到本机。</p>
          </div>
          <div class="settings-row-control">
            <n-button
              type="primary"
              size="small"
              attr-type="submit"
              :loading="savingDownloadSettings"
              :disabled="savingDownloadSettings"
            >
              {{ savingDownloadSettings ? '正在保存…' : '保存设置' }}
            </n-button>
          </div>
        </div>

        <p v-if="downloadSettingsError" class="error-banner settings-error">
          {{ downloadSettingsError.message }}
        </p>
      </form>
    </template>

    <template v-else>
      <p v-if="settingsError" class="error-banner settings-error">{{ settingsError.message }}</p>

      <form v-if="showAppIdForm" class="settings-list" @submit.prevent="saveAppIdHandler">
        <div class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="8.5" cy="15.5" r="3.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M11 13 19 5m-3 0h3v3"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <label class="settings-row-title" for="settings-app-id">app_id</label>
            <p>仅提交给 115 官方开放平台，用于扫码授权。不会写入任务文件或前端存储。</p>
          </div>
          <div class="settings-row-control settings-app-form">
            <n-input
              id="settings-app-id"
              v-model:value="appIdInput"
              class="settings-app-input"
              autocomplete="off"
              spellcheck="false"
              placeholder="请输入你自己的开放平台 app_id"
              :disabled="savingAppId"
            />
            <n-button
              type="primary"
              size="small"
              attr-type="submit"
              :loading="savingAppId"
              :disabled="savingAppId"
            >
              {{ savingAppId ? '正在保存…' : '保存' }}
            </n-button>
            <n-button
              v-if="configured"
              secondary
              size="small"
              :disabled="savingAppId"
              @click="cancelAppIdEdit"
            >
              取消
            </n-button>
          </div>
        </div>
      </form>

      <div v-else class="settings-list">
        <div class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="8.5" cy="15.5" r="3.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M11 13 19 5m-3 0h3v3"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>app_id</strong>
            <p>仅提交给 115 官方开放平台，用于扫码授权。不会写入任务文件或前端存储。</p>
          </div>
          <div class="settings-row-control">
            <code class="settings-code">{{ bootstrap?.appId }}</code>
            <n-button secondary size="small" @click="beginAppIdEdit">更换 app_id</n-button>
          </div>
        </div>

        <div class="settings-row">
          <span class="settings-row-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M12 3.5 19 6v5.2c0 4.2-2.8 7.3-7 9.3-4.2-2-7-5.1-7-9.3V6l7-2.5Z"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
              <path
                d="m9 12 2 2 4-4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div class="settings-row-copy">
            <strong>扫码授权</strong>
            <p>
              授权后的 token 与刷新凭证只保存在 Rust 与系统钥匙串，页面只接收二维码图片和展示字段。
            </p>
          </div>
        </div>
      </div>
    </template>
  </main>
</template>
