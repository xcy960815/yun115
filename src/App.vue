<script setup lang="ts">
import { NConfigProvider, darkTheme } from 'naive-ui'
import { dateZhCN, useAppTheme, zhCN } from './ui/naive'

const { isDark, themeOverrides: activeThemeOverrides } = useAppTheme()
</script>

<template>
  <n-config-provider
    :locale="zhCN"
    :date-locale="dateZhCN"
    :theme="isDark ? darkTheme : undefined"
    :theme-overrides="activeThemeOverrides"
  >
    <router-view />
  </n-config-provider>
</template>
