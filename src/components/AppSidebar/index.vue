<script setup lang="ts">
import { computed, h, type FunctionalComponent } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useConfirm } from '../../composables/useConfirm'
import { useOfflineActiveCount } from '../../composables/useOfflineActiveCount'
import { useSession } from '../../composables/useSession'
import { message, useAppTheme } from '../../ui/naive'
const route = useRoute()
const router = useRouter()
const {
  authenticated,
  phaseTag,
  signOut,
  signingOut,
  switchingAccountId,
  accountsError,
  bootstrap
} = useSession()
const { askConfirm } = useConfirm()
const { activeCount: offlineActiveCount } = useOfflineActiveCount()
const { appearance, setAppearance } = useAppTheme()

interface RailItem {
  key: string
  label: string
  icon: FunctionalComponent
  activeIcon?: FunctionalComponent
}

function strokeIcon(paths: string[], strokeWidth = '1.7'): FunctionalComponent {
  return () =>
    h(
      'svg',
      {
        viewBox: '0 0 24 24',
        fill: 'none',
        xmlns: 'http://www.w3.org/2000/svg',
        'aria-hidden': 'true'
      },
      paths.map((d) =>
        h('path', {
          d,
          stroke: 'currentColor',
          'stroke-width': strokeWidth,
          'stroke-linecap': 'round',
          'stroke-linejoin': 'round'
        })
      )
    )
}

function fillIcon(paths: string[]): FunctionalComponent {
  return () =>
    h(
      'svg',
      {
        viewBox: '0 0 24 24',
        fill: 'none',
        xmlns: 'http://www.w3.org/2000/svg',
        'aria-hidden': 'true'
      },
      paths.map((d) => h('path', { d, fill: 'currentColor' }))
    )
}

const HOUSE_OUTLINE = 'M4 10.5 12 4l8 6.5V20a1 1 0 0 1-1 1h-5v-6H10v6H5a1 1 0 0 1-1-1v-9.5Z'
const HOUSE_FILL =
  'M11.35 3.5a1 1 0 0 1 1.3 0l7.5 6.13a1 1 0 0 1 .35.76V20a1.5 1.5 0 0 1-1.5 1.5h-4.25a.75.75 0 0 1-.75-.75v-4.9a.6.6 0 0 0-.6-.6h-2.8a.6.6 0 0 0-.6.6v4.9a.75.75 0 0 1-.75.75H5A1.5 1.5 0 0 1 3.5 20v-9.61a1 1 0 0 1 .35-.76l7.5-6.13Z'

const mainItems: RailItem[] = [
  {
    key: 'files',
    label: '主页',
    icon: strokeIcon([HOUSE_OUTLINE]),
    activeIcon: fillIcon([HOUSE_FILL])
  },
  {
    key: 'cloud',
    label: '云下载',
    icon: strokeIcon([
      'M7.5 18h9a4 4 0 0 0 .4-8 5.5 5.5 0 0 0-10.5 1.6A3.5 3.5 0 0 0 7.5 18Z',
      'M12 10v5m0 0 2.2-2.2M12 15l-2.2-2.2'
    ])
  },
  {
    key: 'share',
    label: '分享',
    icon: strokeIcon([
      'M15.5 5a2.5 2.5 0 1 0 5 0 2.5 2.5 0 0 0-5 0Z',
      'M3.5 12a2.5 2.5 0 1 0 5 0 2.5 2.5 0 0 0-5 0Z',
      'M15.5 19a2.5 2.5 0 1 0 5 0 2.5 2.5 0 0 0-5 0Z',
      'm8.2 10.8 7.6-4.6M8.2 13.2l7.6 4.6'
    ])
  },
  {
    key: 'recycle',
    label: '回收站',
    icon: strokeIcon([
      'M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7'
    ])
  },
  {
    key: 'downloads',
    label: '传输',
    icon: strokeIcon(['M8 4v13m0 0-3-3m3 3 3-3M16 20V7m0 0-3 3m3-3 3 3'])
  }
]

const settingsItem: RailItem = {
  key: 'settings',
  label: '设置',
  icon: strokeIcon([
    'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z',
    'M10.7 3.2a1.3 1.3 0 0 1 2.6 0l.1 1a1.3 1.3 0 0 0 1.9 1l.9-.4a1.3 1.3 0 0 1 1.8 1.8l-.4.9a1.3 1.3 0 0 0 1 1.9l1 .1a1.3 1.3 0 0 1 0 2.6l-1 .1a1.3 1.3 0 0 0-1 1.9l.4.9a1.3 1.3 0 0 1-1.8 1.8l-.9-.4a1.3 1.3 0 0 0-1.9 1l-.1 1a1.3 1.3 0 0 1-2.6 0l-.1-1a1.3 1.3 0 0 0-1.9-1l-.9.4a1.3 1.3 0 0 1-1.8-1.8l.4-.9a1.3 1.3 0 0 0-1-1.9l-1-.1a1.3 1.3 0 0 1 0-2.6l1-.1a1.3 1.3 0 0 0 1-1.9l-.4-.9a1.3 1.3 0 0 1 1.8-1.8l.9.4a1.3 1.3 0 0 0 1.9-1l.1-1Z'
  ])
}

const appearanceLabel = computed(() =>
  appearance.value === 'light' ? '浅色' : appearance.value === 'dark' ? '深色' : '跟随系统'
)

function cycleAppearance() {
  const next =
    appearance.value === 'light' ? 'dark' : appearance.value === 'dark' ? 'system' : 'light'
  setAppearance(next)
}

const activeKey = computed(() => (typeof route.name === 'string' ? route.name : 'files'))

const canEnterLogin = computed(() => !authenticated.value)

function onSelect(key: string) {
  if (key === 'appearance') {
    cycleAppearance()
    return
  }
  if (key === 'logout') {
    if (authenticated.value && !signingOut.value && !switchingAccountId.value) {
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
    } else if (!authenticated.value) void router.push({ name: 'login' })
    return
  }
  if (key !== activeKey.value) void router.push({ name: key })
}
</script>

<template>
  <nav aria-label="主导航" class="app-rail">
    <div class="rail-nav">
      <button
        v-for="item in mainItems"
        :key="item.key"
        type="button"
        @click="onSelect(item.key)"
        :class="['rail-item', activeKey === item.key ? 'is-active' : undefined]"
      >
        <span class="rail-icon-wrap">
          <component
            :is="activeKey === item.key && item.activeIcon ? item.activeIcon : item.icon"
          />
          <span
            v-if="item.key === 'cloud' && offlineActiveCount > 0"
            :title="`进行中 ${offlineActiveCount} 个`"
            class="rail-badge"
            >{{ offlineActiveCount > 99 ? '99+' : offlineActiveCount }}</span
          >
        </span>
        <span>{{ item.label }}</span>
      </button>
    </div>

    <div class="rail-spacer" />

    <button
      type="button"
      :disabled="!canEnterLogin"
      :title="canEnterLogin ? '去登录' : undefined"
      @click="canEnterLogin && router.push({ name: 'login' })"
      class="rail-user"
    >
      <span aria-hidden="true" class="rail-avatar">
        <svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
          <circle cx="12" cy="8.6" r="3.4" stroke="currentColor" stroke-width="1.7" />
          <path
            d="M5.5 19.4a6.8 6.8 0 0 1 13 0"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
          />
        </svg>
      </span>
      <span class="rail-user-name">{{ phaseTag }}</span>
      <span v-if="bootstrap" class="rail-user-meta">v{{ bootstrap.appVersion }}</span>
    </button>

    <div class="rail-nav">
      <button
        type="button"
        @click="onSelect(settingsItem.key)"
        :class="['rail-item', activeKey === settingsItem.key ? 'is-active' : undefined]"
      >
        <component :is="settingsItem.icon" />
        <span>{{ settingsItem.label }}</span>
      </button>
      <button
        type="button"
        :title="`外观：${appearanceLabel}（点击切换）`"
        @click="onSelect('appearance')"
        class="rail-item"
      >
        <svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
          <path
            d="M12 3a7 7 0 0 0 9 9 9 9 0 1 1-9-9Z"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linejoin="round"
          />
          <path
            d="m17.5 3.5 1 2.5 2.5 1-2.5 1-1 2.5-1-2.5-2.5-1 2.5-1 1-2.5Z"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linejoin="round"
          />
        </svg>
        <span>{{ appearanceLabel }}</span>
      </button>
      <button
        type="button"
        @click="onSelect('logout')"
        class="rail-item"
        :disabled="signingOut || !!switchingAccountId"
        :title="authenticated ? '退出当前账号' : '登录'"
      >
        <svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
          <template v-if="authenticated">
            <path
              d="M14 4h4a1.5 1.5 0 0 1 1.5 1.5v13A1.5 1.5 0 0 1 18 20h-4M10 8l-4 4 4 4M6 12h9"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </template>
          <template v-else>
            <path
              d="M10 4H6a1.5 1.5 0 0 0-1.5 1.5v13A1.5 1.5 0 0 0 6 20h4M14 8l4 4-4 4M18 12H9"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </template>
        </svg>
        <span>{{ authenticated ? '退出登录' : '登录' }}</span>
      </button>
    </div>
  </nav>
</template>

<style lang="less" scoped>
@import './AppSidebar.less';
</style>
