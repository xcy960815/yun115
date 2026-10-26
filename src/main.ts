import { createApp } from 'vue'
import App from './App.vue'
import router from './router'
import './styles/global.css'
import { installDevPreview } from './utils/devPreview'

// 开发预览桩：仅在无 Tauri 后端的 dev 构建里生效；生产构建中该分支整体被移除。
if (import.meta.env.DEV) {
  installDevPreview()
}

createApp(App).use(router).mount('#app')
