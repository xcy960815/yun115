import { createRouter, createWebHashHistory } from 'vue-router'
import { useSession } from '../composables/useSession'

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    {
      path: '/',
      redirect: '/files'
    },
    {
      path: '/setup',
      name: 'setup',
      component: () => import('../pages/SetupPage.vue'),
      meta: { title: '首次设置', public: true }
    },
    {
      path: '/login',
      name: 'login',
      component: () => import('../pages/LoginPage.vue'),
      meta: { title: '登录', public: true }
    },
    {
      path: '/files',
      name: 'files',
      component: () => import('../pages/FilesPage.vue'),
      meta: { title: '主页', requiresAuth: true }
    },
    {
      path: '/cloud',
      name: 'cloud',
      component: () => import('../pages/CloudDownloadPage.vue'),
      meta: { title: '云下载', requiresAuth: true }
    },
    {
      path: '/share',
      name: 'share',
      component: () => import('../pages/SharePage.vue'),
      meta: { title: '分享', requiresAuth: true }
    },
    {
      path: '/recycle',
      name: 'recycle',
      component: () => import('../pages/RecyclePage.vue'),
      meta: { title: '回收站', requiresAuth: true }
    },
    {
      path: '/downloads',
      name: 'downloads',
      component: () => import('../pages/DownloadsPage.vue'),
      meta: { title: '传输', requiresAuth: true }
    },
    {
      path: '/settings',
      name: 'settings',
      component: () => import('../pages/SettingsPage.vue'),
      meta: { title: '设置', requiresAuth: true }
    },
    {
      path: '/:pathMatch(.*)*',
      redirect: '/files'
    }
  ]
})

router.beforeEach(async (to) => {
  const {
    bootstrapping,
    bootstrap,
    bootError,
    editingAppId,
    configured,
    authenticated,
    previewMode
  } = useSession()

  if (bootstrapping.value || bootError.value || !bootstrap.value) {
    return true
  }

  if (!configured.value) {
    // Preview: browse main shell without app_id; login still requires app_id.
    if (previewMode.value) {
      if (to.name === 'login') return { name: 'files' }
      return true
    }
    if (to.name !== 'setup') return { name: 'setup' }
    return true
  }

  if (!authenticated.value) {
    if (editingAppId.value) {
      if (to.name !== 'setup') return { name: 'setup' }
      return true
    }
    // Allow preview shell even after app_id is set but before login,
    // only while previewMode is still on (normally cleared on save).
    if (previewMode.value) {
      return true
    }
    if (to.name !== 'login') return { name: 'login' }
    return true
  }

  if (to.name === 'login' || to.name === 'setup') {
    return { name: 'files' }
  }

  return true
})

export default router
