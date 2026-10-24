import type { GlobalThemeOverrides } from 'naive-ui'
import { createDiscreteApi, darkTheme, dateZhCN, zhCN } from 'naive-ui'
import { computed, ref, watchEffect } from 'vue'

/** Match reference-sampled --accent (#007aff) light theme. */
export const themeOverrides: GlobalThemeOverrides = {
  common: {
    primaryColor: '#007aff',
    primaryColorHover: '#3b93ff',
    primaryColorPressed: '#0069d9',
    primaryColorSuppl: '#409cff',
    borderRadius: '8px',
    borderRadiusSmall: '6px',
    fontFamily:
      "-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'PingFang SC', 'Helvetica Neue', sans-serif"
  },
  Button: {
    fontWeight: '500',
    heightMedium: '34px',
    heightSmall: '30px',
    paddingMedium: '0 14px',
    paddingSmall: '0 12px',
    borderRadius: '8px',
    borderRadiusSmall: '8px'
  },
  Layout: {
    color: 'transparent',
    siderColor: 'transparent'
  },
  DataTable: {
    borderRadius: '12px',
    thColor: 'transparent',
    thTextColor: '#8a919e',
    tdColor: 'transparent',
    tdColorHover: '#f2f4f7',
    borderColor: '#eef0f3',
    thFontWeight: '500',
    fontSizeSmall: '13px',
    fontSizeMedium: '13px'
  },
  Drawer: {
    borderRadius: '16px'
  },
  Card: {
    borderRadius: '16px'
  },
  Modal: {
    borderRadius: '16px'
  },
  Dialog: {
    borderRadius: '16px'
  },
  Popover: {
    borderRadius: '12px'
  },
  Dropdown: {
    borderRadius: '12px'
  }
}

export const darkThemeOverrides: GlobalThemeOverrides = {
  common: {
    primaryColor: '#409cff',
    primaryColorHover: '#6bb2ff',
    primaryColorPressed: '#2f8bef',
    primaryColorSuppl: '#409cff',
    borderRadius: '8px',
    borderRadiusSmall: '6px',
    fontFamily:
      "-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'PingFang SC', 'Helvetica Neue', sans-serif"
  },
  Button: {
    fontWeight: '500',
    heightMedium: '34px',
    heightSmall: '30px',
    paddingMedium: '0 14px',
    paddingSmall: '0 12px',
    borderRadius: '8px',
    borderRadiusSmall: '8px'
  },
  Layout: {
    color: 'transparent',
    siderColor: 'transparent'
  },
  DataTable: {
    borderRadius: '12px',
    thColor: 'transparent',
    thTextColor: '#6d747f',
    tdColor: 'transparent',
    tdColorHover: 'rgba(255, 255, 255, 0.06)',
    borderColor: '#2e323b',
    thFontWeight: '500',
    fontSizeSmall: '13px',
    fontSizeMedium: '13px'
  },
  Drawer: {
    borderRadius: '16px'
  },
  Card: {
    borderRadius: '16px'
  },
  Modal: {
    borderRadius: '16px'
  },
  Dialog: {
    borderRadius: '16px'
  },
  Popover: {
    borderRadius: '12px'
  },
  Dropdown: {
    borderRadius: '12px'
  }
}

export { zhCN, dateZhCN }

export type Appearance = 'light' | 'dark' | 'system'

const APPEARANCE_KEY = 'yun115.appearance'

const systemDark = ref(
  typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches
)

if (typeof window !== 'undefined') {
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (event) => {
    systemDark.value = event.matches
  })
}

function readAppearance(): Appearance {
  if (typeof localStorage === 'undefined') return 'light'
  const stored = localStorage.getItem(APPEARANCE_KEY)
  return stored === 'light' || stored === 'dark' || stored === 'system' ? stored : 'light'
}

const appearance = ref<Appearance>(readAppearance())

const isDark = computed(
  () => appearance.value === 'dark' || (appearance.value === 'system' && systemDark.value)
)

function setAppearance(next: Appearance) {
  appearance.value = next
  localStorage.setItem(APPEARANCE_KEY, next)
}

// CSS 变量通过 data-theme 切换,与 Naive 主题保持同一来源。
watchEffect(() => {
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.theme = isDark.value ? 'dark' : 'light'
  }
})

/** 应用外观状态,供 NConfigProvider、离散 API 与切换控件共用。 */
export function useAppTheme() {
  return {
    appearance,
    isDark,
    setAppearance,
    themeOverrides: computed(() => (isDark.value ? darkThemeOverrides : themeOverrides))
  }
}

const configProviderPropsRef = computed(() => ({
  locale: zhCN,
  dateLocale: dateZhCN,
  theme: isDark.value ? darkTheme : null,
  themeOverrides: isDark.value ? darkThemeOverrides : themeOverrides
}))

export const { dialog, message } = createDiscreteApi(['dialog', 'message'], {
  configProviderProps: configProviderPropsRef
})
