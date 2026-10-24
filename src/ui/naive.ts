import type { GlobalThemeOverrides } from 'naive-ui'
import { createDiscreteApi, darkTheme, dateZhCN, zhCN } from 'naive-ui'
import { computed, ref, watchEffect } from 'vue'

/** Match existing --accent (#1677ff) light theme. */
export const themeOverrides: GlobalThemeOverrides = {
  common: {
    primaryColor: '#1677ff',
    primaryColorHover: '#3c8cff',
    primaryColorPressed: '#0e5fd8',
    primaryColorSuppl: '#4d9fff',
    borderRadius: '10px',
    borderRadiusSmall: '6px',
    fontFamily:
      "-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'PingFang SC', 'Helvetica Neue', sans-serif"
  },
  Button: {
    fontWeight: '500',
    heightMedium: '34px',
    heightSmall: '28px',
    paddingMedium: '0 16px',
    paddingSmall: '0 12px',
    borderRadius: '999px',
    borderRadiusSmall: '999px'
  },
  Layout: {
    color: 'transparent',
    siderColor: 'transparent'
  },
  Menu: {
    itemTextColor: '#4e5969',
    itemTextColorHover: '#1d2129',
    itemTextColorActive: '#1677ff',
    itemTextColorActiveHover: '#1677ff',
    itemIconColor: '#4e5969',
    itemIconColorHover: '#1d2129',
    itemIconColorActive: '#1677ff',
    itemIconColorActiveHover: '#1677ff',
    itemColorActive: '#e6f4ff',
    itemColorActiveHover: '#e6f4ff',
    itemColorHover: '#f2f6ff',
    borderRadius: '10px',
    fontSize: '13px',
    itemHeight: '38px'
  },
  DataTable: {
    borderRadius: '12px',
    thColor: 'transparent',
    thTextColor: '#86909c',
    tdColor: 'transparent',
    tdColorHover: '#f2f6ff',
    borderColor: '#f2f4f7',
    thFontWeight: '600'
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
  },
  Breadcrumb: {
    fontSize: '12px',
    itemTextColor: '#86909c',
    itemTextColorHover: '#1677ff',
    itemTextColorActive: '#1d2129',
    separatorColor: '#c9cdd4'
  }
}

export const darkThemeOverrides: GlobalThemeOverrides = {
  common: {
    primaryColor: '#4d9fff',
    primaryColorHover: '#6fb1ff',
    primaryColorPressed: '#3d8fe0',
    primaryColorSuppl: '#4d9fff',
    borderRadius: '10px',
    borderRadiusSmall: '6px',
    fontFamily:
      "-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'PingFang SC', 'Helvetica Neue', sans-serif"
  },
  Button: {
    fontWeight: '500',
    heightMedium: '34px',
    heightSmall: '28px',
    paddingMedium: '0 16px',
    paddingSmall: '0 12px',
    borderRadius: '999px',
    borderRadiusSmall: '999px'
  },
  Layout: {
    color: 'transparent',
    siderColor: 'transparent'
  },
  Menu: {
    itemTextColor: '#a6b1c4',
    itemTextColorHover: '#e8edf5',
    itemTextColorActive: '#7db8ff',
    itemTextColorActiveHover: '#7db8ff',
    itemIconColor: '#a6b1c4',
    itemIconColorHover: '#e8edf5',
    itemIconColorActive: '#7db8ff',
    itemIconColorActiveHover: '#7db8ff',
    itemColorActive: 'rgba(77, 159, 255, 0.16)',
    itemColorActiveHover: 'rgba(77, 159, 255, 0.16)',
    itemColorHover: 'rgba(77, 159, 255, 0.1)',
    borderRadius: '10px',
    fontSize: '13px',
    itemHeight: '38px'
  },
  DataTable: {
    borderRadius: '12px',
    thColor: 'transparent',
    thTextColor: '#5f6c82',
    tdColor: 'transparent',
    tdColorHover: 'rgba(77, 159, 255, 0.1)',
    borderColor: '#232d3f',
    thFontWeight: '600'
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
  },
  Breadcrumb: {
    fontSize: '12px',
    itemTextColor: '#5f6c82',
    itemTextColorHover: '#4d9fff',
    itemTextColorActive: '#e8edf5',
    separatorColor: '#5f6c82'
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
