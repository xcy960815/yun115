<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import {
  fetchUserInfo,
  toDesktopError,
  type DesktopError,
  type UserInfo
} from '../api/desktop'
import PreviewBanner from '../components/PreviewBanner.vue'
import { useDownloads } from '../composables/useDownloads'
import { useSession } from '../composables/useSession'
import { formatBytes } from '../utils/format'

const {
  bootstrap,
  appIdInput,
  editingAppId,
  savingAppId,
  settingsError,
  configured,
  previewMode,
  authenticated,
  liveAccessError,
  handleAuthError,
  beginAppIdEdit,
  cancelAppIdEdit,
  saveAppIdHandler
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

/** Show the editor when unset, editing, or previewing without a configured id. */
const showAppIdForm = computed(
  () => !configured.value || editingAppId.value || (previewMode.value && !bootstrap.value?.appId)
)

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

onMounted(() => {
  void loadDownloadSettings()
  if (!configured.value && !editingAppId.value) {
    beginAppIdEdit()
  }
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
  <main class="browser-view">
    <PreviewBanner />

    <section class="browser-header">
      <div>
        <p class="eyebrow">设置</p>
        <h2>应用与下载</h2>
      </div>
    </section>

    <section class="panel setup-panel" aria-label="账号信息">
      <header class="download-head">
        <div>
          <p class="eyebrow">账号</p>
          <h3>账号信息</h3>
        </div>
        <div v-if="authenticated" class="download-head-actions">
          <button
            type="button"
            class="button button--ghost button--small"
            :disabled="userInfoLoading"
            @click="loadUserInfo"
          >
            {{ userInfoLoading ? '正在刷新…' : '刷新' }}
          </button>
        </div>
      </header>
      <p class="muted">来自官方 Open API <code>/open/user/info</code>，只读展示；未登录时不请求、不填充假数据。</p>

      <div v-if="userInfoLoading && !userInfo" class="empty-state">正在读取账号信息…</div>
      <p v-else-if="userInfoError" class="error-banner">{{ userInfoError.message }}</p>
      <dl v-else-if="userInfo" class="user-info-list">
        <div v-if="displayName">
          <dt>昵称</dt>
          <dd>{{ displayName }}</dd>
        </div>
        <div>
          <dt>用户 ID</dt>
          <dd>{{ userInfo.userId }}</dd>
        </div>
        <div v-if="spaceLabel">
          <dt>已用 / 总空间</dt>
          <dd>{{ spaceLabel }}</dd>
        </div>
        <div v-if="userInfo.vipLevelName">
          <dt>会员</dt>
          <dd>{{ userInfo.vipLevelName }}</dd>
        </div>
      </dl>
      <div v-else class="empty-state">
        <strong v-if="previewMode && !authenticated">界面预览 · 账号</strong>
        <strong v-else>未登录</strong>
        <span v-if="previewMode && !authenticated">
          预览仅示意布局。登录后将调用官方接口显示昵称、用户 ID、空间与会员信息。
        </span>
        <span v-else>登录后可查看昵称、用户 ID、空间用量与会员等级。</span>
      </div>
    </section>

    <section class="panel setup-panel" aria-label="app_id 设置">
      <p class="eyebrow">开放平台</p>
      <h3>app_id</h3>
      <p class="muted">仅提交给 115 官方开放平台，用于扫码授权。不会写入任务文件或前端存储。</p>

      <template v-if="!showAppIdForm">
        <code class="app-id">{{ bootstrap?.appId }}</code>
        <div class="form-actions">
          <button type="button" class="button button--ghost" @click="beginAppIdEdit">
            更换 app_id
          </button>
        </div>
      </template>

      <form v-else class="setup-form" @submit.prevent="saveAppIdHandler">
        <label for="settings-app-id">app_id</label>
        <input
          id="settings-app-id"
          v-model="appIdInput"
          type="text"
          autocomplete="off"
          spellcheck="false"
          placeholder="请输入你自己的开放平台 app_id"
          :disabled="savingAppId"
        />
        <p v-if="settingsError" class="error-banner">{{ settingsError.message }}</p>
        <div class="form-actions">
          <button type="submit" class="button" :disabled="savingAppId">
            {{ savingAppId ? '正在保存…' : '保存' }}
          </button>
          <button
            v-if="configured"
            type="button"
            class="button button--ghost"
            :disabled="savingAppId"
            @click="cancelAppIdEdit"
          >
            取消
          </button>
        </div>
      </form>
      <p v-if="previewMode && !authenticated" class="hint">
        预览模式下可在此填写 app_id；保存后将离开预览并进入登录流程。不会伪造登录状态。
      </p>
    </section>

    <section class="panel download-panel" aria-label="下载设置">
      <header class="download-head">
        <p class="eyebrow">下载设置</p>
      </header>
      <form class="download-settings" @submit.prevent="saveDownloadSettingsFlow">
        <label>
          <span>并发任务数</span>
          <input
            v-model.number="downloadConcurrencyInput"
            type="number"
            min="1"
            max="5"
            step="1"
            :disabled="savingDownloadSettings"
          />
        </label>
        <label>
          <span>限速（KiB/s）</span>
          <input
            v-model.number="downloadRateLimitInput"
            type="number"
            min="0"
            max="1048576"
            step="1"
            :disabled="savingDownloadSettings"
          />
        </label>
        <label class="download-settings-check">
          <input
            v-model="closeToTrayInput"
            type="checkbox"
            :disabled="savingDownloadSettings"
          />
          <span>关闭时最小化到托盘</span>
        </label>
        <div class="download-settings-actions">
          <button type="submit" class="button button--small" :disabled="savingDownloadSettings">
            {{ savingDownloadSettings ? '正在保存…' : '保存设置' }}
          </button>
        </div>
        <p class="hint download-settings-hint">
          并发 1–5；限速填 0 表示不限速，否则 128–1,048,576 KiB/s。开启「关闭时最小化到托盘」后，点窗口关闭会隐藏到菜单栏托盘，可再打开；关闭该选项则退出应用。设置立即生效并保存到本机。
        </p>
        <p v-if="downloadSettingsError" class="error-banner download-settings-hint">
          {{ downloadSettingsError.message }}
        </p>
      </form>
    </section>
  </main>
</template>
