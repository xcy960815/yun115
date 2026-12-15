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
          path: 'login',
          name: 'login',
          component: () => import('../pages/LoginPage/index.vue')
        },
        {
          path: 'files',
          name: 'files',
          component: () => import('../pages/FilesPage/index.vue')
        },
        {
          path: 'cloud',
          name: 'cloud',
          component: () => import('../pages/CloudDownloadPage/index.vue')
        },
        {
          path: 'recycle',
          name: 'recycle',
          component: () => import('../pages/RecyclePage/index.vue')
        },
        {
          path: 'downloads',
          name: 'downloads',
          component: () => import('../pages/DownloadsPage/index.vue')
        },
        {
          path: 'settings',
          name: 'settings',
          component: () => import('../pages/SettingsPage/index.vue')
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
