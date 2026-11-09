<script setup lang="ts">
import { NButton } from 'naive-ui'
import { computed, onMounted, onUnmounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import AppSidebar from '../../components/AppSidebar/index.vue'
import AppTitlebar from '../../components/AppTitlebar/index.vue'
import { useDownloadListenerLifecycle } from '../../composables/useDownloads'
import { useUploadListenerLifecycle } from '../../composables/useUploads'
import { useSession } from '../../composables/useSession'
import { installMagnetDeepLinkListener } from '../../composables/useMagnetDeepLink'

const route = useRoute()
const router = useRouter()
const { bootstrapping, bootstrap, bootError, authenticated, configured, phaseTag, loadBootstrap } =
  useSession()
const { initDownloads } = useDownloadListenerLifecycle()
const { initUploads } = useUploadListenerLifecycle()

const showSidebar = computed(() => !bootstrapping.value && !bootError.value && !!bootstrap.value)

let stopMagnetListener: (() => void) | undefined

onMounted(() => {
  void initDownloads()
  void initUploads()
  void loadBootstrap()
  void installMagnetDeepLinkListener().then((stop) => {
    stopMagnetListener = stop
  })
})

onUnmounted(() => {
  stopMagnetListener?.()
  stopMagnetListener = undefined
})

watch([authenticated, configured, bootstrapping], () => {
  if (bootstrapping.value || bootError.value || !bootstrap.value) return
  if (route.name === 'login') {
    if (authenticated.value) void router.replace({ name: 'files' })
    else if (!configured.value) void router.replace({ name: 'settings' })
  }
})
</script>

<template>
  <div v-if="showSidebar" class="app-shell-frame">
    <AppTitlebar />
    <div class="app-shell-body">
      <AppSidebar />
      <div class="app-main">
        <RouterView />
      </div>
    </div>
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
        <RouterView />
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
