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
  },
  Layout: {
    color: 'transparent',
    siderColor: 'color-mix(in srgb, #ffffff 92%, transparent)',
    siderBorderColor: 'rgba(24, 55, 101, 0.1)'
  },
  Menu: {
    itemTextColor: '#66738a',
    itemTextColorHover: '#172033',
    itemTextColorActive: '#235bd0',
    itemTextColorActiveHover: '#235bd0',
    itemIconColor: '#66738a',
    itemIconColorHover: '#172033',
    itemIconColorActive: '#235bd0',
    itemIconColorActiveHover: '#235bd0',
    itemColorActive: '#e8efff',
    itemColorActiveHover: '#e8efff',
    itemColorHover: 'rgba(47, 111, 237, 0.06)',
    borderRadius: '10px',
    fontSize: '13px',
    itemHeight: '40px'
  },
  DataTable: {
    borderRadius: '14px',
    thColor: 'transparent',
    thTextColor: '#66738a',
    tdColor: 'transparent',
    tdColorHover: 'rgba(47, 111, 237, 0.06)',
    borderColor: 'rgba(24, 55, 101, 0.1)',
    thFontWeight: '700'
  },
  Drawer: {
    borderRadius: '16px'
  },
  Breadcrumb: {
    fontSize: '12px',
    itemTextColor: '#66738a',
    itemTextColorHover: '#2f6fed',
    itemTextColorActive: '#172033',
    separatorColor: '#9aa8bd'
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
