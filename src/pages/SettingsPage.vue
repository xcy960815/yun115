<script setup lang="ts">
import { NButton, NCheckbox, NEmpty, NInput, NInputNumber, NSpin } from 'naive-ui'
import { computed, onMounted, ref, watch } from 'vue'
import { fetchUserInfo, toDesktopError, type DesktopError, type UserInfo } from '../api/desktop'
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
          <n-button
            secondary
            size="small"
            :loading="userInfoLoading"
            :disabled="userInfoLoading"
            @click="loadUserInfo"
          >
            {{ userInfoLoading ? '正在刷新…' : '刷新' }}
          </n-button>
        </div>
      </header>
      <p class="muted">
        来自官方 Open API <code>/open/user/info</code>，只读展示；未登录时不请求、不填充假数据。
      </p>

      <n-spin
        v-if="userInfoLoading && !userInfo"
        show
        description="正在读取账号信息…"
        class="panel-empty panel-empty--compact"
      />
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
      <n-empty v-else class="panel-empty panel-empty--compact">
        <template #default>
          <strong>{{ previewMode && !authenticated ? '界面预览 · 账号' : '未登录' }}</strong>
          <p class="muted empty-desc">
            {{
              previewMode && !authenticated
                ? '预览仅示意布局。登录后将调用官方接口显示昵称、用户 ID、空间与会员信息。'
                : '登录后可查看昵称、用户 ID、空间用量与会员等级。'
            }}
          </p>
        </template>
      </n-empty>
    </section>

    <section class="panel setup-panel" aria-label="app_id 设置">
      <p class="eyebrow">开放平台</p>
      <h3>app_id</h3>
      <p class="muted">仅提交给 115 官方开放平台，用于扫码授权。不会写入任务文件或前端存储。</p>

      <template v-if="!showAppIdForm">
        <code class="app-id">{{ bootstrap?.appId }}</code>
        <div class="form-actions">
          <n-button secondary @click="beginAppIdEdit">更换 app_id</n-button>
        </div>
      </template>

      <form v-else class="setup-form" @submit.prevent="saveAppIdHandler">
        <label for="settings-app-id">app_id</label>
        <n-input
          id="settings-app-id"
          v-model:value="appIdInput"
          autocomplete="off"
          spellcheck="false"
          placeholder="请输入你自己的开放平台 app_id"
          :disabled="savingAppId"
        />
        <p v-if="settingsError" class="error-banner">{{ settingsError.message }}</p>
        <div class="form-actions">
          <n-button
            type="primary"
            attr-type="submit"
            :loading="savingAppId"
            :disabled="savingAppId"
          >
            {{ savingAppId ? '正在保存…' : '保存' }}
          </n-button>
          <n-button v-if="configured" secondary :disabled="savingAppId" @click="cancelAppIdEdit">
            取消
          </n-button>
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
          <n-input-number
            v-model:value="downloadConcurrencyInput"
            :min="1"
            :max="5"
            :step="1"
            :disabled="savingDownloadSettings"
          />
        </label>
        <label>
          <span>限速（KiB/s）</span>
          <n-input-number
            v-model:value="downloadRateLimitInput"
            :min="0"
            :max="1048576"
            :step="1"
            :disabled="savingDownloadSettings"
          />
        </label>
        <n-checkbox v-model:checked="closeToTrayInput" :disabled="savingDownloadSettings">
          关闭时最小化到托盘
        </n-checkbox>
        <div class="download-settings-actions">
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
        <p class="hint download-settings-hint">
          并发 1–5；限速填 0 表示不限速，否则 128–1,048,576
          KiB/s。开启「关闭时最小化到托盘」后，点窗口关闭会隐藏到菜单栏托盘，可再打开；关闭该选项则退出应用。设置立即生效并保存到本机。
        </p>
        <p v-if="downloadSettingsError" class="error-banner download-settings-hint">
          {{ downloadSettingsError.message }}
        </p>
      </form>
    </section>
  </main>
</template>
