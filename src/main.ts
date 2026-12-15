import { createApp } from 'vue'
import App from './App.vue'
import router from './router'
import './styles/global.css'
import './styles/shared.less'
import './styles/files.less'

createApp(App).use(router).mount('#app')
