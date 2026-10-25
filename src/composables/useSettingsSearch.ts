import { ref } from 'vue'

// 标题栏与设置页共享的临时搜索词；离开设置页时由标题栏清空，不写入路由或本机设置。
const settingsSearchQuery = ref('')

export function useSettingsSearch() {
  return {
    settingsSearchQuery,
    clearSettingsSearch: () => {
      settingsSearchQuery.value = ''
    }
  }
}
