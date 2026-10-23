import type { GlobalThemeOverrides } from 'naive-ui'
import { createDiscreteApi, dateZhCN, zhCN } from 'naive-ui'
import { computed } from 'vue'

/** Match existing --accent (#2f6fed) light theme. */
export const themeOverrides: GlobalThemeOverrides = {
  common: {
    primaryColor: '#2f6fed',
    primaryColorHover: '#235bd0',
    primaryColorPressed: '#1e4fb8',
    primaryColorSuppl: '#77a0ff',
    borderRadius: '10px',
    borderRadiusSmall: '8px',
    fontFamily:
      "-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'PingFang SC', 'Helvetica Neue', sans-serif"
  },
  Button: {
    fontWeight: '600',
    heightMedium: '36px',
    heightSmall: '30px',
    paddingMedium: '0 16px',
    paddingSmall: '0 11px'
  }
}

export { zhCN, dateZhCN }

const configProviderPropsRef = computed(() => ({
  locale: zhCN,
  dateLocale: dateZhCN,
  themeOverrides
}))

export const { dialog, message } = createDiscreteApi(['dialog', 'message'], {
  configProviderProps: configProviderPropsRef
})
