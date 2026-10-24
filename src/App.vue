<script setup lang="ts">
import {
  NButton,
  NConfigProvider,
  NDialogProvider,
  NLayout,
  NLayoutContent,
  NLayoutSider,
  NMenu,
  NMessageProvider,
  darkTheme,
  type MenuOption
} from 'naive-ui'
import { computed, h, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useDownloadListenerLifecycle } from './composables/useDownloads'
import { useUploadListenerLifecycle } from './composables/useUploads'
import { useSession } from './composables/useSession'
import { dateZhCN, useAppTheme, zhCN } from './ui/naive'
import type { Appearance } from './ui/naive'

const { appearance, isDark, setAppearance, themeOverrides: activeThemeOverrides } = useAppTheme()

const appearanceOptions: { value: Appearance; label: string }[] = [
  { value: 'light', label: '浅色' },
  { value: 'dark', label: '深色' },
  { value: 'system', label: '跟随系统' }
]
const appearanceLabel = computed(
  () => appearanceOptions.find((item) => item.value === appearance.value)?.label ?? '浅色'
)

function appearanceIcon() {
  const paths =
    appearance.value === 'light'
      ? [
          h('circle', {
            cx: '12',
            cy: '12',
            r: '3.2',
            stroke: 'currentColor',
            'stroke-width': '1.8'
          }),
          h('path', {
            d: 'M12 3.5v2.2m0 12.6v2.2m8.5-8.5h-2.2m-12.6 0H3.5m14.4-5.9-1.6 1.6M8.2 15.8l-1.6 1.6m0-11.8 1.6 1.6m9.6 9.6 1.6 1.6',
            stroke: 'currentColor',
            'stroke-width': '1.8',
            'stroke-linecap': 'round'
          })
        ]
      : appearance.value === 'dark'
        ? [
            h('path', {
              d: 'M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z',
              stroke: 'currentColor',
              'stroke-width': '1.8',
              'stroke-linejoin': 'round'
            })
          ]
        : [
            h('rect', {
              x: '3.5',
              y: '4.5',
              width: '17',
              height: '11.5',
              rx: '2',
              stroke: 'currentColor',
              'stroke-width': '1.8'
            }),
            h('path', {
              d: 'M9 20h6m-3-4v4',
              stroke: 'currentColor',
              'stroke-width': '1.8',
              'stroke-linecap': 'round'
            })
          ]
  return () =>
    h(
      'svg',
      {
        viewBox: '0 0 24 24',
        fill: 'none',
        xmlns: 'http://www.w3.org/2000/svg',
        style: { width: '15px', height: '15px' }
      },
      paths
    )
}

function cycleAppearance() {
  const index = appearanceOptions.findIndex((item) => item.value === appearance.value)
  const next = appearanceOptions[(index + 1) % appearanceOptions.length]
  if (next) setAppearance(next.value)
}

const route = useRoute()
const router = useRouter()
const {
  bootstrapping,
  bootstrap,
  bootError,
  authenticated,
  configured,
  phaseTag,
  loadBootstrap,
  signOut
} = useSession()
const { initDownloads } = useDownloadListenerLifecycle()
const { initUploads } = useUploadListenerLifecycle()

const showSidebar = computed(() => !bootstrapping.value && !bootError.value && !!bootstrap.value)

function navIcon(children: ReturnType<typeof h>[]) {
  return () =>
    h(
      'svg',
      {
        viewBox: '0 0 24 24',
        fill: 'none',
        xmlns: 'http://www.w3.org/2000/svg',
        style: { width: '18px', height: '18px' }
      },
      children
    )
}

const menuOptions = computed<MenuOption[]>(() => [
  {
    label: '主页',
    key: 'files',
    icon: navIcon([
      h('path', {
        d: 'M4 10.5 12 4l8 6.5V20a1 1 0 0 1-1 1h-5v-6H10v6H5a1 1 0 0 1-1-1v-9.5Z',
        stroke: 'currentColor',
        'stroke-width': '1.8',
        'stroke-linejoin': 'round'
      })
    ])
  },
  {
    label: '云下载',
    key: 'cloud',
    icon: navIcon([
      h('path', {
        d: 'M7.5 18h9a4 4 0 0 0 .4-8 5.5 5.5 0 0 0-10.5 1.6A3.5 3.5 0 0 0 7.5 18Z',
        stroke: 'currentColor',
        'stroke-width': '1.8',
        'stroke-linejoin': 'round'
      }),
      h('path', {
        d: 'M12 10v5m0 0 2.2-2.2M12 15l-2.2-2.2',
        stroke: 'currentColor',
        'stroke-width': '1.8',
        'stroke-linecap': 'round',
        'stroke-linejoin': 'round'
      })
    ])
  },
  {
    label: '分享',
    key: 'share',
    icon: navIcon([
      h('circle', { cx: '18', cy: '5', r: '2.5', stroke: 'currentColor', 'stroke-width': '1.8' }),
      h('circle', { cx: '6', cy: '12', r: '2.5', stroke: 'currentColor', 'stroke-width': '1.8' }),
      h('circle', { cx: '18', cy: '19', r: '2.5', stroke: 'currentColor', 'stroke-width': '1.8' }),
      h('path', {
        d: 'm8.2 10.8 7.6-4.6M8.2 13.2l7.6 4.6',
        stroke: 'currentColor',
        'stroke-width': '1.8',
        'stroke-linecap': 'round'
      })
    ])
  },
  {
    label: '回收站',
    key: 'recycle',
    icon: navIcon([
      h('path', {
        d: 'M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7',
        stroke: 'currentColor',
        'stroke-width': '1.8',
        'stroke-linecap': 'round',
        'stroke-linejoin': 'round'
      })
    ])
  },
  {
    label: '传输',
    key: 'downloads',
    icon: navIcon([
      h('path', {
        d: 'M12 4v10m0 0 3.5-3.5M12 14l-3.5-3.5M5 18h14',
        stroke: 'currentColor',
        'stroke-width': '1.8',
        'stroke-linecap': 'round',
        'stroke-linejoin': 'round'
      })
    ])
  },
  {
    label: '设置',
    key: 'settings',
    icon: navIcon([
      h('circle', { cx: '12', cy: '12', r: '3', stroke: 'currentColor', 'stroke-width': '1.8' }),
      h('path', {
        d: 'M12 3.5v2.2m0 12.6v2.2m8.5-8.5h-2.2m-12.6 0H3.5m14.4-5.9-1.6 1.6M8.2 15.8l-1.6 1.6m0-11.8 1.6 1.6m9.6 9.6 1.6 1.6',
        stroke: 'currentColor',
        'stroke-width': '1.8',
        'stroke-linecap': 'round'
      })
    ])
  }
])

const activeMenuKey = computed(() => {
  const name = route.name
  return typeof name === 'string' ? name : 'files'
})

function onMenuUpdate(key: string | number) {
  const name = String(key)
  if (name === activeMenuKey.value) return
  void router.push({ name })
}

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
        <n-layout v-if="showSidebar" has-sider class="app-layout" position="absolute">
          <n-layout-sider
            :width="200"
            :native-scrollbar="false"
            content-style="display: flex; flex-direction: column; height: 100%; padding: 16px 10px 14px;"
            aria-label="主导航"
          >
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

            <n-menu
              class="sidebar-menu"
              :value="activeMenuKey"
              :options="menuOptions"
              :indent="18"
              @update:value="onMenuUpdate"
            />

            <div class="sidebar-footer">
              <n-button
                secondary
                size="small"
                class="sidebar-action"
                title="切换应用外观(浅色 / 深色 / 跟随系统)"
                @click="cycleAppearance"
              >
                <template #icon>
                  <component :is="appearanceIcon()" />
                </template>
                {{ appearanceLabel }}
              </n-button>
              <span class="phase-tag">{{ phaseTag }}</span>
              <n-button
                v-if="!authenticated && configured"
                secondary
                size="small"
                class="sidebar-action"
                @click="router.push({ name: 'login' })"
              >
                登录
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
          </n-layout-sider>

          <n-layout-content
            class="app-frame"
            content-style="padding: 22px 28px 24px; min-height: 100%; display: flex; flex-direction: column;"
          >
            <div class="app-content">
              <RouterView />
            </div>
          </n-layout-content>
        </n-layout>

        <div v-else class="app-shell">
          <div class="app-frame">
            <header class="topbar topbar--solo">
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

            <footer class="app-footer">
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
