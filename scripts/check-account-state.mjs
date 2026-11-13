// Isolated frontend account-state checks. No keychain, real credentials or network requests.
import assert from 'node:assert/strict'
import { mkdtemp, rm } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createServer } from 'vite'
const projectUrl = new URL('../', import.meta.url)
const require = createRequire(new URL('package.json', projectUrl))
const { default: vuePlugin } = await import(require.resolve('@vitejs/plugin-vue'))
const { createSSRApp, h, effectScope } = await import('vue')
const { renderToString } = await import('vue/server-renderer')

const callbacks = new Map()
const listeners = new Map()
const calls = []
let callbackId = 0
let invokeHandler
const deferred = () => {
  let resolve, reject
  const promise = new Promise((yes, no) => {
    resolve = yes
    reject = no
  })
  return { promise, resolve, reject }
}
const tick = async () => {
  for (let i = 0; i < 8; i++) await new Promise((resolve) => setImmediate(resolve))
}
const boot = (id) => ({
  appVersion: 'test',
  coreVersion: 'test',
  authenticated: id !== null,
  activeAccountId: id,
  downloadConcurrency: 3,
  downloadRateLimitKib: 0,
  closeToTray: true
})
let backendId = 'A'
let nextStart = null
let nextSwitchError = null
let snapshotQueue = []
let pendingPause = null
const task = (id) => ({
  id,
  fileId: '1',
  fileName: id,
  destination: '/tmp/synthetic-test/' + id,
  status: 'paused',
  bytesDone: 0,
  bytesTotal: 100,
  error: null
})
invokeHandler = (command, args) => {
  calls.push({ command, args })
  if (command === 'plugin:event|listen') {
    listeners.set(args.event, callbacks.get(args.handler))
    return Promise.resolve(callbackId)
  }
  if (command === 'plugin:event|unlisten' || command === 'cancel_login') return Promise.resolve()
  if (command === 'app_bootstrap') return Promise.resolve(boot(backendId))
  if (command === 'saved_accounts')
    return Promise.resolve(
      ['A', 'B'].map((id) => ({
        id,
        userId: id,
        userName: id,
        current: id === backendId,
        needsLogin: false
      }))
    )
  if (command === 'switch_account') {
    if (nextSwitchError) {
      const error = nextSwitchError
      nextSwitchError = null
      return Promise.reject(error)
    }
    backendId = args.accountId
    return Promise.resolve(boot(backendId))
  }
  if (command === 'start_login') {
    const result = nextStart
    nextStart = null
    return result?.promise ?? Promise.resolve({ loginId: 10, qrDataUrl: 'synthetic-qr' })
  }
  if (command === 'poll_login') return new Promise(() => {})
  if (command === 'download_pause') return pendingPause.promise
  if (command === 'download_snapshot' || command === 'upload_snapshot') {
    assert.equal(args.accountId, backendId, 'snapshot must identify its owner')
    return snapshotQueue.shift()?.promise ?? Promise.resolve([task(`${backendId}-${command}`)])
  }
  if (command === 'logout') {
    backendId = null
    return Promise.resolve(boot(null))
  }
  throw new Error('Unexpected command: ' + command)
}
globalThis.window = {
  matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }),
  __TAURI_INTERNALS__: {
    invoke: (cmd, args) => invokeHandler(cmd, args),
    transformCallback: (callback) => {
      callbacks.set(++callbackId, callback)
      return callbackId
    }
  },
  __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} }
}
// Vite 的依赖缓存与配置相关；不能覆盖同时运行的桌面开发服务的缓存。
const cacheDirectory = await mkdtemp(join(tmpdir(), 'yun115-account-check-'))
let server
try {
  server = await createServer({
    root: fileURLToPath(projectUrl),
    cacheDir: cacheDirectory,
    configFile: false,
    plugins: [
      vuePlugin(),
      {
        name: 'test-memory-router',
        enforce: 'pre',
        transform(code, id) {
          if (id.endsWith('/src/router/index.ts'))
            return code.replaceAll('createWebHashHistory', 'createMemoryHistory')
        }
      }
    ],
    server: { middlewareMode: true, watch: null },
    appType: 'custom',
    logLevel: 'error'
  })
  const { useSession, setSessionHooks } = await server.ssrLoadModule(
    '/src/composables/useSession.ts'
  )
  const { useDownloads, useDownloadListenerLifecycle } = await server.ssrLoadModule(
    '/src/composables/useDownloads.ts'
  )
  const { useUploads, useUploadListenerLifecycle } = await server.ssrLoadModule(
    '/src/composables/useUploads.ts'
  )
  const session = useSession()
  const downloads = useDownloads()
  const uploads = useUploads()
  session.applyBootstrap(boot('A'))
  await downloads.initDownloads()
  await uploads.initUploads()

  // Adding and canceling an account preserves the logged-in account.
  await session.startLoginFlow()
  assert.equal(session.login.value?.loginId, 10)
  assert.equal(session.currentAccountId.value, 'A')
  session.cancelLoginFlow()
  await tick()
  assert.equal(session.currentAccountId.value, 'A')
  assert.equal(session.login.value, null)
  nextStart = deferred()
  const delayedStart = nextStart
  const starting = session.startLoginFlow()
  session.cancelLoginFlow()
  delayedStart.resolve({ loginId: 11, qrDataUrl: 'late-qr' })
  await starting
  assert.equal(session.login.value, null)
  assert.ok(calls.some((call) => call.command === 'cancel_login' && call.args.loginId === 11))

  // Failed switch cannot replace the current account or falsely mark success.
  nextSwitchError = { code: 'KEYCHAIN', message: 'synthetic write failure' }
  await session.switchSavedAccount('B')
  assert.equal(session.currentAccountId.value, 'A')
  assert.equal(session.accountsError.value?.code, 'KEYCHAIN')
  let readyOnSwitch = false
  setSessionHooks({
    onAuthenticated: () => {
      readyOnSwitch = session.liveAccessError() === null
    }
  })

  // An old snapshot, progress event and operation response cannot add A tasks to B.
  const slowSnapshot = deferred()
  snapshotQueue.push(slowSnapshot)
  const oldSnapshot = downloads.syncDownloadSnapshot()
  pendingPause = deferred()
  const oldPause = downloads.pauseDownloadFlow(task('A-pausing'))
  await session.switchSavedAccount('B')
  assert.ok(readyOnSwitch, 'new page data loads must be allowed once switch commits')
  await downloads.syncDownloadSnapshot()
  await uploads.syncUploadSnapshot()
  slowSnapshot.resolve([task('A-late-snapshot')])
  pendingPause.resolve(task('A-late-pause'))
  await Promise.all([oldSnapshot, oldPause])
  listeners.get('download:progress')({ payload: { accountId: 'A', task: task('A-late-event') } })
  listeners.get('upload:progress')({ payload: { accountId: 'A', task: task('A-late-upload') } })
  assert.deepEqual(
    downloads.downloads.value.map((t) => t.id),
    ['B-download_snapshot']
  )
  assert.deepEqual(
    uploads.uploads.value.map((t) => t.id),
    ['B-upload_snapshot']
  )
  listeners.get('download:progress')({ payload: { accountId: 'B', task: task('B-event') } })
  assert.equal(downloads.downloads.value.length, 2)
  assert.equal(calls.find((call) => call.command === 'download_pause').args.accountId, 'A')

  // A -> B -> A can have the same owner ID but still must reject an older snapshot.
  const slowB = deferred()
  snapshotQueue.push(slowB)
  const oldest = downloads.syncDownloadSnapshot()
  backendId = 'A'
  session.applyBootstrap(boot('A'))
  await downloads.syncDownloadSnapshot()
  backendId = 'B'
  session.applyBootstrap(boot('B'))
  await downloads.syncDownloadSnapshot()
  slowB.resolve([task('B-stale-before-round-trip')])
  await oldest
  assert.deepEqual(
    downloads.downloads.value.map((t) => t.id),
    ['B-download_snapshot']
  )
  // Route guard and real SFC rendering: a logged-in user can reach Add account.
  await session.loadBootstrap()
  const savedWindow = globalThis.window
  delete globalThis.window
  const { default: router } = await server.ssrLoadModule('/src/router/index.ts')
  await router.push({ name: 'login' })
  assert.equal(
    router.currentRoute.value.name,
    'login',
    'logged-in users must be allowed to add an account'
  )
  const { default: LoginPage } = await server.ssrLoadModule('/src/pages/LoginPage/index.vue')
  const loginHtml = await renderToString(createSSRApp({ render: () => h(LoginPage) }).use(router))
  assert.ok(loginHtml.includes('添加账号'))
  globalThis.window = savedWindow
  await session.loadSavedAccounts()
  delete globalThis.window
  await router.push({ name: 'settings' })
  const { default: SettingsPage } = await server.ssrLoadModule('/src/pages/SettingsPage/index.vue')
  const settingsHtml = await renderToString(
    createSSRApp({ render: () => h(SettingsPage) }).use(router)
  )
  for (const label of ['已保存账号', '添加账号', '当前账号', '切换'])
    assert.ok(settingsHtml.includes(label))

  globalThis.window = savedWindow

  // The shell's synchronous account watcher clears old lists before B's snapshot resolves.
  const lifecycle = effectScope()
  const originalWarn = console.warn
  console.warn = (...args) => {
    if (!String(args[0]).includes('onUnmounted')) originalWarn(...args)
  }
  lifecycle.run(() => {
    useDownloadListenerLifecycle()
    useUploadListenerLifecycle()
  })
  console.warn = originalWarn
  downloads.mergeDownloadView(task('B-before-switch'), 'B')
  const pendingDownload = deferred(),
    pendingUpload = deferred()
  snapshotQueue.push(pendingDownload, pendingUpload)
  backendId = 'A'
  session.applyBootstrap(boot('A'))
  assert.deepEqual(downloads.downloads.value, [])
  assert.deepEqual(uploads.uploads.value, [])
  pendingDownload.resolve([task('A-new-download')])
  pendingUpload.resolve([task('A-new-upload')])
  await tick()
  assert.equal(downloads.downloads.value[0].id, 'A-new-download')
  assert.equal(uploads.uploads.value[0].id, 'A-new-upload')
  lifecycle.stop()
  await session.signOut()
  await downloads.syncDownloadSnapshot()
  await uploads.syncUploadSnapshot()
  assert.equal(session.currentAccountId.value, null)
  assert.deepEqual(downloads.downloads.value, [])
  assert.deepEqual(uploads.uploads.value, [])
  downloads.disposeDownloads()
  uploads.disposeUploads()
  console.log(
    'PASS: route guard, account/login SFCs, immediate list clearing, add/cancel, late QR cancellation, failed/successful switch, scoped IPC, late snapshots/events/actions, round-trip snapshot race, logout clearing'
  )
} finally {
  await server?.close()
  await rm(cacheDirectory, { recursive: true, force: true })
}
