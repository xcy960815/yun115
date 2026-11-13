import { createRouter, createWebHashHistory } from 'vue-router'

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    {
      path: '/',
      component: () => import('../layouts/AppLayout/index.vue'),
      children: [
        {
          path: '',
          redirect: '/files'
        },
        {
          path: 'setup',
          name: 'setup',
          redirect: '/settings'
        },
        {
          path: 'login',
          name: 'login',
          component: () => import('../pages/LoginPage/index.vue'),
          meta: { title: '登录' }
        },
        {
          path: 'files',
          name: 'files',
          component: () => import('../pages/FilesPage/index.vue'),
          meta: { title: '主页' }
        },
        {
          path: 'cloud',
          name: 'cloud',
          component: () => import('../pages/CloudDownloadPage/index.vue'),
          meta: { title: '云下载' }
        },
        {
          path: 'share',
          name: 'share',
          component: () => import('../pages/SharePage/index.vue'),
          meta: { title: '分享' }
        },
        {
          path: 'recycle',
          name: 'recycle',
          component: () => import('../pages/RecyclePage/index.vue'),
          meta: { title: '回收站' }
        },
        {
          path: 'downloads',
          name: 'downloads',
          component: () => import('../pages/DownloadsPage/index.vue'),
          meta: { title: '传输' }
        },
        {
          path: 'settings',
          name: 'settings',
          component: () => import('../pages/SettingsPage/index.vue'),
          meta: { title: '设置' }
        },
        {
          path: ':pathMatch(.*)*',
          redirect: '/files'
        }
      ]
    }
  ]
})

export default router
