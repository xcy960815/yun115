<script setup lang="ts">
import { NButton } from 'naive-ui'
import { computed, onMounted, onUnmounted } from 'vue'
import { useRoute } from 'vue-router'
import AppSidebar from '../../components/AppSidebar/index.vue'
import AppTitlebar from '../../components/AppTitlebar/index.vue'
import UpdateModal from '../../components/UpdateModal/index.vue'
import { useDownloadListenerLifecycle } from '../../composables/useDownloads'
import { useUploadListenerLifecycle } from '../../composables/useUploads'
import { useSession } from '../../composables/useSession'
import { installMagnetDeepLinkListener } from '../../composables/useMagnetDeepLink'
import { useUpdaterCheck } from '../../composables/useUpdaterCheck'

const route = useRoute()
const { bootstrapping, bootstrap, bootError, currentAccountId, phaseTag, loadBootstrap } =
  useSession()
const { initDownloads } = useDownloadListenerLifecycle()
const { initUploads } = useUploadListenerLifecycle()
const {
  updateInfo,
  updateBannerDismissed,
  updateInstalling,
  updateStage,
  updateProgress,
  checkUpdatesOnStartup,
  checkForUpdates,
  installUpdate,
  setUpdateModalOpen,
  dismissUpdateBanner,
  ignoreUpdateVersion
} = useUpdaterCheck(computed(() => bootstrap.value?.appVersion ?? ''))

const showSidebar = computed(() => !bootstrapping.value && !bootError.value && !!bootstrap.value)

let stopMagnetListener: (() => void) | undefined
let startupUpdateTimer: number | undefined

onMounted(() => {
  void initDownloads()
  void initUploads()
  void loadBootstrap()
  void installMagnetDeepLinkListener().then((stop) => {
    stopMagnetListener = stop
  })
  if (
    checkUpdatesOnStartup.value &&
    typeof window !== 'undefined' &&
    '__TAURI_INTERNALS__' in window
  ) {
    startupUpdateTimer = window.setTimeout(() => {
      startupUpdateTimer = undefined
      void checkForUpdates({ silent: true })
    }, 3000)
  }
})

onUnmounted(() => {
  if (startupUpdateTimer !== undefined) {
    window.clearTimeout(startupUpdateTimer)
    startupUpdateTimer = undefined
  }
  stopMagnetListener?.()
  stopMagnetListener = undefined
})
</script>

<template>
  <div v-if="showSidebar" class="app-shell-frame">
    <AppTitlebar />
    <div class="app-shell-body">
      <AppSidebar />
      <div class="app-main">
        <div
          v-if="updateInfo && !updateBannerDismissed"
          role="status"
          aria-live="polite"
          class="app-update-banner"
        >
          <span class="app-update-banner-copy">
            发现新版本 v{{ updateInfo.latestVersion }}（当前 v{{ updateInfo.currentVersion }}）
          </span>
          <span v-if="updateInstalling" class="app-update-banner-status">
            {{
              updateStage === 'restarting'
                ? '正在安装并重启…'
                : updateProgress === null
                  ? '正在下载更新…'
                  : `正在下载更新（${updateProgress}%）…`
            }}
          </span>
          <span v-else class="app-update-banner-actions">
            <button type="button" class="is-primary" @click="installUpdate">立即更新</button>
            <button type="button" @click="setUpdateModalOpen(true)">查看详情</button>
            <button type="button" @click="ignoreUpdateVersion(updateInfo.latestVersion)">
              忽略此版本
            </button>
            <button type="button" @click="dismissUpdateBanner">关闭</button>
          </span>
        </div>
        <RouterView :key="route.name === 'login' ? 'login' : (currentAccountId ?? 'signed-out')" />
      </div>
    </div>
    <UpdateModal />
  </div>

  <div v-else class="app-shell">
    <div class="app-frame">
      <header :class="['topbar', 'topbar--solo']">
        <div class="brand">
          <svg viewBox="0 0 40 40" aria-hidden="true" class="brand-mark">
            <rect width="40" height="40" rx="11" fill="currentColor" />
            <path
              d="M20 10v12m0 0 5-5m-5 5-5-5M12 26v3h16v-3"
              fill="none"
              stroke="white"
              stroke-width="2.4"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          <div>
            <h1>Yun115</h1>
            <p>macOS 桌面客户端 · 独立实现</p>
          </div>
        </div>
        <div class="topbar-actions">
          <span class="phase-tag">{{ phaseTag }}</span>
        </div>
      </header>

      <main v-if="bootError" class="state-page">
        <section :class="['panel', 'setup-panel']">
          <p class="eyebrow">启动失败</p>
          <h2>无法读取本机状态</h2>
          <p class="muted">{{ bootError.message }}</p>
          <n-button type="primary" @click="loadBootstrap">重试</n-button>
        </section>
      </main>

      <main v-else-if="bootstrapping || !bootstrap" class="state-page">
        <p class="muted">正在启动…</p>
      </main>

      <div v-else class="app-content">
        <RouterView :key="route.name === 'login' ? 'login' : (currentAccountId ?? 'signed-out')" />
      </div>

      <footer class="app-footer">
        <span v-if="bootstrap">
          应用 {{ bootstrap.appVersion }} · 核心 {{ bootstrap.coreVersion }}
        </span>
        <span>仅使用 115 官方开放平台接口</span>
      </footer>
    </div>
  </div>
</template>

<style lang="less" scoped>
@import './AppLayout.less';
</style>
