<script setup lang="ts">
import { NButton, NConfigProvider, NDialogProvider, NMessageProvider } from 'naive-ui'
import { computed, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useDownloadListenerLifecycle } from './composables/useDownloads'
import { useUploadListenerLifecycle } from './composables/useUploads'
import { useSession } from './composables/useSession'
import { dateZhCN, themeOverrides, zhCN } from './ui/naive'

const route = useRoute()
const router = useRouter()
const {
  bootstrapping,
  bootstrap,
  bootError,
  authenticated,
  previewMode,
  shellReady,
  editingAppId,
  configured,
  phaseTag,
  loadBootstrap,
  signOut
} = useSession()
const { initDownloads } = useDownloadListenerLifecycle()
const { initUploads } = useUploadListenerLifecycle()

const showChrome = computed(() => !bootstrapping.value && !bootError.value && !!bootstrap.value)
/** Left sidebar + main frame (preview or logged-in). Hidden on setup/login boot screens. */
const showSidebar = computed(() => {
  if (!showChrome.value || !shellReady.value) return false
  return route.name !== 'setup' && route.name !== 'login'
})

const navItems = [
  { name: 'files', label: '主页' },
  { name: 'cloud', label: '云下载' },
  { name: 'share', label: '分享' },
  { name: 'recycle', label: '回收站' },
  { name: 'downloads', label: '传输' },
  { name: 'settings', label: '设置' }
] as const

onMounted(() => {
  void initDownloads()
  void initUploads()
  void loadBootstrap().then(() => {
    void router.replace(route.fullPath)
  })
})

watch(
  [authenticated, previewMode, () => bootstrap.value?.appIdConfigured, editingAppId, bootstrapping],
  () => {
    if (bootstrapping.value || bootError.value || !bootstrap.value) return
    void router.replace(route.fullPath)
  }
)
</script>

<template>
  <n-config-provider :locale="zhCN" :date-locale="dateZhCN" :theme-overrides="themeOverrides">
    <n-message-provider>
      <n-dialog-provider>
        <div class="app-shell" :class="{ 'app-shell--sidebar': showSidebar }">
          <aside v-if="showSidebar" class="sidebar" aria-label="主导航">
            <div class="sidebar-brand">
              <svg class="brand-mark" viewBox="0 0 40 40" aria-hidden="true">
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
              <div class="sidebar-brand-text">
                <h1>Yun115</h1>
                <p>桌面客户端</p>
              </div>
            </div>

            <nav class="sidebar-nav">
              <RouterLink
                v-for="item in navItems"
                :key="item.name"
                :to="{ name: item.name }"
                class="sidebar-link"
                active-class="sidebar-link--active"
              >
                <span class="sidebar-link-icon" aria-hidden="true">
                  <svg v-if="item.name === 'files'" viewBox="0 0 24 24" fill="none">
                    <path
                      d="M4 10.5 12 4l8 6.5V20a1 1 0 0 1-1 1h-5v-6H10v6H5a1 1 0 0 1-1-1v-9.5Z"
                      stroke="currentColor"
                      stroke-width="1.8"
                      stroke-linejoin="round"
                    />
                  </svg>
                  <svg v-else-if="item.name === 'cloud'" viewBox="0 0 24 24" fill="none">
                    <path
                      d="M7.5 18h9a4 4 0 0 0 .4-8 5.5 5.5 0 0 0-10.5 1.6A3.5 3.5 0 0 0 7.5 18Z"
                      stroke="currentColor"
                      stroke-width="1.8"
                      stroke-linejoin="round"
                    />
                    <path
                      d="M12 10v5m0 0 2.2-2.2M12 15l-2.2-2.2"
                      stroke="currentColor"
                      stroke-width="1.8"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    />
                  </svg>
                  <svg v-else-if="item.name === 'share'" viewBox="0 0 24 24" fill="none">
                    <circle cx="18" cy="5" r="2.5" stroke="currentColor" stroke-width="1.8" />
                    <circle cx="6" cy="12" r="2.5" stroke="currentColor" stroke-width="1.8" />
                    <circle cx="18" cy="19" r="2.5" stroke="currentColor" stroke-width="1.8" />
                    <path
                      d="m8.2 10.8 7.6-4.6M8.2 13.2l7.6 4.6"
                      stroke="currentColor"
                      stroke-width="1.8"
                      stroke-linecap="round"
                    />
                  </svg>
                  <svg v-else-if="item.name === 'recycle'" viewBox="0 0 24 24" fill="none">
                    <path
                      d="M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7"
                      stroke="currentColor"
                      stroke-width="1.8"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    />
                  </svg>
                  <svg v-else-if="item.name === 'downloads'" viewBox="0 0 24 24" fill="none">
                    <path
                      d="M12 4v10m0 0 3.5-3.5M12 14l-3.5-3.5M5 18h14"
                      stroke="currentColor"
                      stroke-width="1.8"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    />
                  </svg>
                  <svg v-else viewBox="0 0 24 24" fill="none">
                    <circle cx="12" cy="12" r="3" stroke="currentColor" stroke-width="1.8" />
                    <path
                      d="M12 3.5v2.2m0 12.6v2.2m8.5-8.5h-2.2m-12.6 0H3.5m14.4-5.9-1.6 1.6M8.2 15.8l-1.6 1.6m0-11.8 1.6 1.6m9.6 9.6 1.6 1.6"
                      stroke="currentColor"
                      stroke-width="1.8"
                      stroke-linecap="round"
                    />
                  </svg>
                </span>
                <span class="sidebar-link-label">{{ item.label }}</span>
              </RouterLink>
            </nav>

            <div class="sidebar-footer">
              <span class="phase-tag">{{ phaseTag }}</span>
              <n-button
                v-if="previewMode && !authenticated && !configured"
                secondary
                size="small"
                class="sidebar-action"
                @click="router.push({ name: 'settings' })"
              >
                填写 app_id
              </n-button>
              <n-button
                v-if="authenticated"
                secondary
                size="small"
                class="sidebar-action"
                @click="signOut"
              >
                退出登录
              </n-button>
              <p v-if="bootstrap" class="sidebar-meta muted">
                {{ bootstrap.appVersion }} · {{ bootstrap.coreVersion }}
              </p>
            </div>
          </aside>

          <div class="app-frame">
            <header v-if="!showSidebar" class="topbar topbar--solo">
              <div class="brand">
                <svg class="brand-mark" viewBox="0 0 40 40" aria-hidden="true">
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
              <section class="panel setup-panel">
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

            <footer v-if="!showSidebar" class="app-footer">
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
