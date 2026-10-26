<script setup lang="ts">
import { NButton, NConfigProvider, NDialogProvider, NMessageProvider, darkTheme } from 'naive-ui'
import { computed, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import AppSidebar from './components/AppSidebar.vue'
import AppTitlebar from './components/AppTitlebar.vue'
import { useDownloadListenerLifecycle } from './composables/useDownloads'
import { useUploadListenerLifecycle } from './composables/useUploads'
import { useSession } from './composables/useSession'
import { dateZhCN, useAppTheme, zhCN } from './ui/naive'
import appShellStyles from './styles/app-shell.module.css'
import sharedStyles from './styles/shared.module.css'

const { isDark, themeOverrides: activeThemeOverrides } = useAppTheme()

const route = useRoute()
const router = useRouter()
const { bootstrapping, bootstrap, bootError, authenticated, configured, phaseTag, loadBootstrap } =
  useSession()
const { initDownloads } = useDownloadListenerLifecycle()
const { initUploads } = useUploadListenerLifecycle()

const showSidebar = computed(() => !bootstrapping.value && !bootError.value && !!bootstrap.value)

onMounted(() => {
  void initDownloads()
  void initUploads()
  void loadBootstrap()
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
  <n-config-provider
    :locale="zhCN"
    :date-locale="dateZhCN"
    :theme="isDark ? darkTheme : undefined"
    :theme-overrides="activeThemeOverrides"
  >
    <n-message-provider>
      <n-dialog-provider>
        <div v-if="showSidebar" :class="appShellStyles['app-shell-frame']">
          <AppTitlebar />
          <div :class="appShellStyles['app-shell-body']">
            <AppSidebar />
            <div :class="appShellStyles['app-main']">
              <RouterView />
            </div>
          </div>
        </div>

        <div v-else :class="sharedStyles['app-shell']">
          <div :class="sharedStyles['app-frame']">
            <header :class="[sharedStyles['topbar'], sharedStyles['topbar--solo']]">
              <div :class="sharedStyles['brand']">
                <svg viewBox="0 0 40 40" aria-hidden="true" :class="sharedStyles['brand-mark']">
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
              <div :class="sharedStyles['topbar-actions']">
                <span :class="sharedStyles['phase-tag']">{{ phaseTag }}</span>
              </div>
            </header>

            <main v-if="bootError" :class="sharedStyles['state-page']">
              <section :class="[sharedStyles['panel'], sharedStyles['setup-panel']]">
                <p :class="sharedStyles['eyebrow']">启动失败</p>
                <h2>无法读取本机状态</h2>
                <p :class="sharedStyles['muted']">{{ bootError.message }}</p>
                <n-button type="primary" @click="loadBootstrap">重试</n-button>
              </section>
            </main>

            <main v-else-if="bootstrapping || !bootstrap" :class="sharedStyles['state-page']">
              <p :class="sharedStyles['muted']">正在启动…</p>
            </main>

            <div v-else :class="sharedStyles['app-content']">
              <RouterView />
            </div>

            <footer :class="sharedStyles['app-footer']">
              <span v-if="bootstrap">
                应用 {{ bootstrap.appVersion }} · 核心 {{ bootstrap.coreVersion }}
              </span>
              <span>仅使用 115 官方开放平台接口</span>
            </footer>
          </div>
        </div>
      </n-dialog-provider>
    </n-message-provider>
  </n-config-provider>
</template>
