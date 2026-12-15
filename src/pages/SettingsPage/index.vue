<script setup lang="ts">
import { NButton, NInputNumber, NSpin, NSwitch } from 'naive-ui'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { fetchUserInfo, toDesktopError, type DesktopError, type UserInfo } from '../../api'
import AppIcon from '../../components/AppIcon.vue'
import { useConfirm } from '../../composables/useConfirm'
import { useDownloads } from '../../composables/useDownloads'
import { useSession } from '../../composables/useSession'
import { useSettingsSearch } from '../../composables/useSettingsSearch'
import { useUpdaterCheck } from '../../composables/useUpdaterCheck'
import { message } from '../../ui/naive'
import { formatBytes } from '../../utils/format'

type SettingsTab = 'account' | 'transfer'
interface SettingsSearchEntry {
  id: string
  tab: SettingsTab
  title: string
  description: string
  keywords: string[]
}

const router = useRouter()
const { askConfirm } = useConfirm()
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
  handleAuthError,
  signOut,
  signingOut
} = useSession()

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
const tabTitle = computed(() =>
  searching.value ? '搜索结果' : activeTab.value === 'transfer' ? '传输设置' : '账号'
)

const userInfo = ref<UserInfo | null>(null)
const userInfoLoading = ref(false)
const userInfoError = ref<DesktopError | null>(null)
let userInfoRequest = 0

const spaceLabel = computed(() => {
  const info = userInfo.value
  if (!info || info.spaceUsed === null || info.spaceTotal === null) return null
  return `${formatBytes(info.spaceUsed)} / ${formatBytes(info.spaceTotal)}`
})
const displayName = computed(() => userInfo.value?.userName || null)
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

const categoryLabels: Record<SettingsTab, string> = { account: '账号', transfer: '传输设置' }

const STATIC_SEARCH_ENTRIES: SettingsSearchEntry[] = [
  {
    id: 'saved-accounts',
    tab: 'account',
    title: '已保存账号',
    description: '添加账号、查看登录状态和切换账号。',
    keywords: ['多账号', '列表', '切换', '添加', '保存', '登录']
  },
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
  },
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

const allSearchEntries = computed<SettingsSearchEntry[]>(() => {
  const dynamic: SettingsSearchEntry[] = []
  if (!authenticated.value) {
    dynamic.push({
      id: 'account-login',
      tab: 'account',
      title: '未登录',
      description: '登录后可查看昵称、用户 ID、空间用量与会员等级。',
      keywords: ['账号', '登录', '未登录', '昵称', '用户 ID', '空间', '会员', '用户信息', '配置']
    })
  } else if (userInfoError.value) {
    dynamic.push({
      id: 'account-error',
      tab: 'account',
      title: '无法读取账号信息',
      description: '账号信息读取失败，可在账号页重试。',
      keywords: ['账号', '错误', '失败', '重试', '刷新', '用户信息']
    })
  } else if (userInfoLoading.value && !userInfo.value) {
    dynamic.push({
      id: 'account-loading',
      tab: 'account',
      title: '正在读取账号信息',
      description: '来自官方 Open API /open/user/info。',
      keywords: ['账号', '加载', '读取', '用户信息', 'open']
    })
  } else if (!userInfo.value) {
    dynamic.push({
      id: 'account-empty',
      tab: 'account',
      title: '暂无账号信息',
      description: '可以刷新后重试，或确认当前登录状态。',
      keywords: ['账号', '刷新', '用户信息', '登录']
    })
  } else {
    if (displayName.value) {
      dynamic.push({
        id: 'account-name',
        tab: 'account',
        title: '昵称',
        description: '账号显示名称。',
        keywords: ['昵称', '用户名', '名称', '账号']
      })
    }
    dynamic.push({
      id: 'account-user-id',
      tab: 'account',
      title: '用户 ID',
      description: '115 账号的唯一标识。',
      keywords: ['用户 ID', '用户ID', 'uid', '账号', 'id']
    })
    if (spaceLabel.value) {
      dynamic.push({
        id: 'account-space',
        tab: 'account',
        title: '已用 / 总空间',
        description: '官方接口返回的空间用量。',
        keywords: ['空间', '容量', '已用', '总空间', '存储']
      })
    }
    if (userInfo.value.vipLevelName) {
      dynamic.push({
        id: 'account-vip',
        tab: 'account',
        title: '会员',
        description: '当前账号的会员等级。',
        keywords: ['会员', 'VIP', '等级']
      })
    }
    dynamic.push({
      id: 'account-source',
      tab: 'account',
      title: '数据来源',
      description: '官方 Open API /open/user/info，只读展示；未登录时不请求、不填充假数据。',
      keywords: ['数据来源', '接口', 'Open API', 'user info', '账号']
    })
  }
  return [...dynamic, ...STATIC_SEARCH_ENTRIES]
})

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

function requestSignOut() {
  askConfirm({
    title: '退出登录',
    body: '确认退出当前账号？正在进行的上传和下载任务将会暂停。',
    confirmLabel: '退出登录',
    danger: false,
    run: async () => {
      await signOut()
      if (accountsError.value) message.error(accountsError.value.message)
    }
  })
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
</script>

<template>
  <main :class="['files-page', 'settings-page', searching ? 'is-searching' : undefined]">
    <header v-if="!searching" role="tablist" aria-label="设置分类" class="settings-tabs">
      <button
        v-for="tab in [
          ['account', 'user', '账号'],
          ['transfer', 'transfer', '传输设置']
        ] as const"
        :key="tab[0]"
        type="button"
        role="tab"
        :aria-selected="activeTab === tab[0]"
        @click="activeTab = tab[0]"
        :class="['settings-tab', activeTab === tab[0] ? 'is-active' : undefined]"
      >
        <AppIcon :name="tab[1]" />
        {{ tab[2] }}
      </button>
    </header>

    <div :class="['files-title-row', 'settings-title-row']">
      <h1>{{ tabTitle }}</h1>
      <span v-if="searching" aria-live="polite" class="settings-search-count">
        {{ searchResults.length }} 个结果
      </span>
      <n-button
        v-else-if="activeTab === 'account' && authenticated"
        text
        type="primary"
        size="small"
        :loading="userInfoLoading"
        :disabled="userInfoLoading || !!switchingAccountId"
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
          @click="openSearchResult(result)"
          class="settings-search-result"
        >
          <span class="settings-search-category">{{ categoryLabels[result.tab] }}</span>
          <span class="settings-search-copy">
            <strong>{{ result.title }}</strong>
            <span class="settings-search-description">{{ result.description }}</span>
          </span>
          <AppIcon name="chevron-right-sm" class="settings-search-chevron" />
        </button>
      </div>

      <div v-else class="settings-list">
        <div :class="['settings-row', 'settings-search-empty']">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="search" /></span>
          <div class="settings-row-copy">
            <strong>没有找到匹配的设置</strong>
            <p>试试「下载」「托盘」或「账号」。</p>
          </div>
          <div class="settings-row-control">
            <n-button secondary size="small" @click="clearSettingsSearch">清除搜索</n-button>
          </div>
        </div>
      </div>
    </template>

    <template v-else-if="activeTab === 'account'">
      <div class="settings-list">
        <div class="settings-row" id="saved-accounts">
          <div class="settings-row-copy">
            <strong>已保存账号</strong>
            <p>扫码后自动保存；切换账号时，后台传输继续由原账号执行。</p>
          </div>
          <div class="settings-row-control">
            <n-button
              secondary
              size="small"
              :disabled="!!switchingAccountId"
              @click="router.push({ name: 'login' })"
              >添加账号</n-button
            >
          </div>
        </div>
        <div v-if="accountsLoading && !savedAccounts.length" class="settings-row">
          <n-spin size="small" /><span>正在读取已保存账号…</span>
        </div>
        <div v-if="accountsError" class="settings-row" role="alert">
          <div class="settings-row-copy">
            <strong>账号操作失败</strong>
            <p>{{ accountsError.message }}</p>
          </div>
          <n-button secondary size="small" @click="loadSavedAccounts">重新读取</n-button>
        </div>
        <div v-for="account in savedAccounts" :key="account.id" class="settings-row">
          <div class="settings-row-copy">
            <strong>{{
              account.userName || (account.userId ? `用户 ${account.userId}` : '已保存账号')
            }}</strong>
            <p>
              {{ account.userId ? `用户 ID：${account.userId} · ` : ''
              }}{{
                account.current
                  ? '当前账号'
                  : account.needsLogin
                    ? '需要重新登录'
                    : '已保存登录状态'
              }}
            </p>
          </div>
          <div class="settings-row-control">
            <n-button
              v-if="account.needsLogin"
              secondary
              size="small"
              :disabled="!!switchingAccountId"
              @click="router.push({ name: 'login' })"
              >重新登录</n-button
            >
            <n-button
              v-else
              secondary
              size="small"
              :disabled="account.current || !!switchingAccountId"
              :loading="switchingAccountId === account.id"
              @click="switchSavedAccount(account.id)"
            >
              {{ account.current ? '当前账号' : '切换' }}
            </n-button>
          </div>
        </div>
        <div
          v-if="!accountsLoading && !accountsError && !savedAccounts.length"
          class="settings-row"
        >
          <div class="settings-row-copy">
            <strong>尚未保存账号</strong>
            <p>登录后会在这里显示。</p>
          </div>
        </div>
        <div v-if="!authenticated" class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="user" /></span>
          <div class="settings-row-copy">
            <strong>未登录</strong>
            <p>登录后可查看昵称、用户 ID、空间用量与会员等级。</p>
          </div>
          <div class="settings-row-control">
            <n-button type="primary" size="small" @click="router.push({ name: 'login' })">
              登录
            </n-button>
          </div>
        </div>

        <div v-else-if="userInfoError" class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="warn" /></span>
          <div class="settings-row-copy">
            <strong>无法读取账号信息</strong>
            <p>{{ userInfoError.message }}</p>
          </div>
          <div class="settings-row-control">
            <n-button secondary size="small" @click="loadUserInfo">重试</n-button>
          </div>
        </div>

        <div v-else-if="userInfoLoading && !userInfo" class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="user" /></span>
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
            <span aria-hidden="true" class="settings-row-icon"><AppIcon name="user" /></span>
            <div class="settings-row-copy">
              <strong>昵称</strong>
              <p>账号显示名称。</p>
            </div>
            <div class="settings-row-control">
              <span class="settings-value">{{ displayName }}</span>
            </div>
          </div>

          <div class="settings-row">
            <span aria-hidden="true" class="settings-row-icon">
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
              <span :class="['settings-value', 'settings-value--mono']">{{ userInfo.userId }}</span>
            </div>
          </div>

          <div v-if="spaceLabel" class="settings-row">
            <span aria-hidden="true" class="settings-row-icon">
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
            <span aria-hidden="true" class="settings-row-icon"><AppIcon name="crown" /></span>
            <div class="settings-row-copy">
              <strong>会员</strong>
              <p>当前账号的会员等级。</p>
            </div>
            <div class="settings-row-control">
              <span class="settings-value">{{ userInfo.vipLevelName }}</span>
            </div>
          </div>

          <div class="settings-row">
            <span aria-hidden="true" class="settings-row-icon"><AppIcon name="info" /></span>
            <div class="settings-row-copy">
              <strong>数据来源</strong>
              <p>
                官方 Open API <code>/open/user/info</code>，只读展示；未登录时不请求、不填充假数据。
              </p>
            </div>
          </div>
        </template>

        <div v-else class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="info" /></span>
          <div class="settings-row-copy">
            <strong>暂无账号信息</strong>
            <p>可以刷新后重试，或确认当前登录状态。</p>
          </div>
          <div class="settings-row-control">
            <n-button secondary size="small" @click="loadUserInfo">刷新</n-button>
          </div>
        </div>

        <div v-if="authenticated" class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="logout" /></span>
          <div class="settings-row-copy">
            <strong>退出登录</strong>
            <p>退出当前账号。正在进行的上传和下载任务将会暂停。</p>
          </div>
          <div class="settings-row-control">
            <n-button
              secondary
              size="small"
              :disabled="signingOut || !!switchingAccountId"
              @click="requestSignOut"
            >
              退出登录
            </n-button>
          </div>
        </div>

        <div class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="gear" /></span>
          <div class="settings-row-copy">
            <strong>应用更新</strong>
            <p>
              当前版本 v{{ appVersionLabel }}。通过 GitHub Releases 检查并安装经过签名的在线更新。
            </p>
            <p v-if="updateCheckNote">{{ updateCheckNote }}</p>
          </div>
          <div class="settings-row-control">
            <n-button
              v-if="updateInfo"
              type="primary"
              size="small"
              :disabled="checkingUpdate"
              @click="setUpdateModalOpen(true)"
            >
              查看 v{{ updateInfo.latestVersion }}
            </n-button>
            <n-button
              secondary
              size="small"
              :loading="checkingUpdate"
              :disabled="checkingUpdate || updateInstalling"
              @click="checkForUpdates()"
            >
              {{ checkingUpdate ? '正在检查…' : '检查更新' }}
            </n-button>
          </div>
        </div>

        <div class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="clock" /></span>
          <div class="settings-row-copy">
            <strong>启动时自动检查更新</strong>
            <p>启动客户端后在后台静默检查是否有新版本；已忽略的版本不会再次弹出提醒。</p>
          </div>
          <div class="settings-row-control">
            <n-switch :value="checkUpdatesOnStartup" @update:value="setCheckUpdatesOnStartup" />
          </div>
        </div>
      </div>
    </template>

    <template v-else-if="activeTab === 'transfer'">
      <form @submit.prevent="saveDownloadSettingsFlow" class="settings-list">
        <div class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="layers" /></span>
          <div class="settings-row-copy">
            <strong>同时下载任务数</strong>
            <p>并发范围 1–5，调整后立即生效。</p>
          </div>
          <div class="settings-row-control">
            <n-input-number
              v-model:value="downloadConcurrencyInput"
              :min="1"
              :max="5"
              :step="1"
              :disabled="savingDownloadSettings"
              class="settings-number"
            />
          </div>
        </div>

        <div class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="speed" /></span>
          <div class="settings-row-copy">
            <strong>下载速度限制</strong>
            <p>填 0 表示不限速，否则范围 128–1,048,576 KiB/s。</p>
          </div>
          <div class="settings-row-control">
            <n-input-number
              v-model:value="downloadRateLimitInput"
              :min="0"
              :max="1048576"
              :step="1"
              :disabled="savingDownloadSettings"
              class="settings-number"
            />
            <span class="settings-unit">KiB/s</span>
          </div>
        </div>

        <div class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="tray" /></span>
          <div class="settings-row-copy">
            <strong>关闭时最小化到托盘</strong>
            <p>开启后点窗口关闭会隐藏到菜单栏托盘，可再次打开；关闭该选项则退出应用。</p>
          </div>
          <div class="settings-row-control">
            <n-switch v-model:value="closeToTrayInput" :disabled="savingDownloadSettings" />
          </div>
        </div>

        <div class="settings-row">
          <span aria-hidden="true" class="settings-row-icon"><AppIcon name="save" /></span>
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

        <p v-if="downloadSettingsError" :class="['error-banner', 'settings-error']">
          {{ downloadSettingsError.message }}
        </p>
      </form>
    </template>
  </main>
</template>

<style lang="less" scoped>
@import './settings.less';
</style>
