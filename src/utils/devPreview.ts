/**
 * 仅用于无 Tauri 后端时的开发预览（`pnpm dev` + 浏览器）：注入合成 IPC，
 * 让界面可以在浏览器里布局验证。打包产物与真实 Tauri 运行不会加载本模块；
 * 除列表/详情/登录页面的只读样例数据外，一切写操作命令都会显式报错。
 */

interface PreviewFile {
  id: string
  name: string
  isDirectory: boolean
  size: number
  modifiedAt: number
  starred: boolean
  suffix: string
  isVideo: boolean
}

const SAMPLE_NAMES = [
  '示例项目资料',
  '设计稿备份',
  '会议记录',
  '示例照片集',
  'sample-video-01.mp4',
  'sample-video-02.mp4',
  '示例文档-产品说明.pdf',
  '示例文档-使用手册.docx',
  '季度报表-01.xlsx',
  '季度报表-02.xlsx',
  '示例图片-风景.jpg',
  '示例图片-人像.png',
  'archive-2024.zip',
  'demo-presentation.pptx',
  'notes.txt'
] as const

function buildSampleFiles(): PreviewFile[] {
  const files: PreviewFile[] = []
  const now = Date.now()
  let day = 0
  for (let index = 0; index < 57; index += 1) {
    const isDirectory = index % 9 === 0
    const base: string = SAMPLE_NAMES[index % SAMPLE_NAMES.length] ?? '示例文件'
    const suffixIndex = Math.floor(index / SAMPLE_NAMES.length)
    const name = isDirectory
      ? `示例文件夹 ${String.fromCharCode(65 + ((index / 9) % 7))}`
      : suffixIndex > 0
        ? base.replace(/(\.\w+)$/, `-${suffixIndex}$1`)
        : base
    const suffix = name.includes('.') ? (name.split('.').pop() ?? '') : ''
    const isVideo = ['mp4', 'mkv', 'mov'].includes(suffix.toLowerCase())
    files.push({
      id: `dev-${index + 1}`,
      name,
      isDirectory,
      size: isDirectory ? 0 : (((index * 7919) % 900) + 1) * 1024 * (isVideo ? 4096 : 7),
      // CloudFile.modifiedAt 为秒（见 utils/format.ts）。
      modifiedAt: Math.floor((now - day * 86_400_000 - index * 3_600_000) / 1000),
      starred: index % 11 === 3,
      suffix,
      isVideo
    })
    day += 1
  }
  return files
}

const sampleFiles = buildSampleFiles()

function matchFilter(file: PreviewFile, filter: string): boolean {
  if (filter === 'starred') return file.starred
  if (filter === 'image') return ['jpg', 'jpeg', 'png', 'gif', 'webp'].includes(file.suffix)
  if (filter === 'video') return file.isVideo
  if (filter === 'document')
    return ['pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx', 'txt'].includes(file.suffix)
  return true
}

function samplePage(rawArgs: Record<string, unknown>) {
  // list_files 的参数包裹在 { query } 内；search_files 同构。
  const args = (rawArgs.query ?? rawArgs) as Record<string, unknown>
  const search = typeof args.keyword === 'string' ? args.keyword.toLowerCase() : ''
  const filter = typeof args.filter === 'string' ? args.filter : 'all'
  const folderId = typeof args.folderId === 'string' ? args.folderId : '0'
  const scopeFiles = search
    ? sampleFiles.filter((file) => file.name.toLowerCase().includes(search))
    : sampleFiles
  const filtered = scopeFiles.filter(
    (file) => matchFilter(file, filter) && (folderId === '0' || file.isDirectory)
  )
  const order = typeof args.order === 'string' ? args.order : 'file_name'
  const ascending = args.ascending !== false
  const sorted = [...filtered].sort((left, right) => {
    const factor = ascending ? 1 : -1
    if (order === 'file_size') return (left.size - right.size) * factor
    if (order === 'user_utime') return (left.modifiedAt - right.modifiedAt) * factor
    return left.name.localeCompare(right.name, 'zh-Hans-CN') * factor
  })
  const offset = typeof args.offset === 'number' ? args.offset : 0
  const limit = typeof args.limit === 'number' ? args.limit : 50
  const path =
    folderId === '0'
      ? [{ id: '0', name: '全部文件' }]
      : [
          { id: '0', name: '全部文件' },
          { id: folderId, name: '示例文件夹' }
        ]
  return {
    files: sorted.slice(offset, offset + limit),
    path,
    count: sorted.length,
    offset,
    limit,
    hasMore: offset + limit < sorted.length
  }
}

const bootstrap = {
  appVersion: '0.1.0',
  coreVersion: '0.1.0-preview',
  // 预览态恒为已登录，以便浏览器里直接验证列表布局；真实运行不受影响。
  authenticated: true,
  activeAccountId: 'preview-account',
  downloadConcurrency: 3,
  downloadRateLimitKib: 0,
  closeToTray: false
}

function sampleRecyclePage(rawArgs: Record<string, unknown>) {
  // list_recycle 的参数包裹在 { query } 内。
  const args = (rawArgs.query ?? rawArgs) as Record<string, unknown>
  const offset = typeof args.offset === 'number' ? args.offset : 0
  const limit = typeof args.limit === 'number' ? args.limit : 30
  const nowSeconds = Math.floor(Date.now() / 1000)
  const items = sampleFiles.slice(0, 23).map((file, index) => ({
    id: `recycle-${index + 1}`,
    name: file.name,
    isDirectory: file.isDirectory,
    size: file.isDirectory ? 0 : file.size,
    deletedAt: nowSeconds - (index + 1) * 86_400 - index * 3_600,
    parentName: index % 3 === 0 ? '示例文件夹' : '全部文件',
    status: index === 5 ? -1 : 0
  }))
  return {
    items: items.slice(offset, offset + limit),
    count: items.length,
    offset,
    limit,
    hasMore: offset + limit < items.length,
    passwordProtected: false
  }
}

const OFFLINE_SAMPLES = [
  {
    name: 'sample-video-01.mp4',
    url: 'https://example.com/media/sample-video-01.mp4',
    status: 1,
    percent: 64
  },
  {
    name: 'sample-video-02.mp4',
    url: 'https://example.com/media/sample-video-02.mp4',
    status: 2,
    percent: 100
  },
  {
    name: '季度报表合集 2026',
    url: 'magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567',
    status: 1,
    percent: 12
  },
  {
    name: '示例文档-产品说明.pdf',
    url: 'https://example.com/docs/spec.pdf',
    status: 2,
    percent: 100
  },
  {
    name: 'archive-2024.zip',
    url: 'https://example.com/arch/archive-2024.zip',
    status: -1,
    percent: 0
  },
  {
    name: '示例图片-风景.jpg',
    url: 'https://example.com/img/landscape.jpg',
    status: 2,
    percent: 100
  },
  {
    name: 'demo-presentation.pptx',
    url: 'https://example.com/deck/demo.pptx',
    status: 0,
    percent: 0
  },
  { name: 'notes.txt', url: 'ftp://example.com/notes.txt', status: 2, percent: 100 }
] as const

function sampleOfflinePage(rawArgs: Record<string, unknown>) {
  // list_offline_tasks 的参数包裹在 { query: { page } } 内。
  const args = (rawArgs.query ?? rawArgs) as Record<string, unknown>
  const pageNo = typeof args.page === 'number' ? args.page : 1
  const pageSize = 10
  const tasks = OFFLINE_SAMPLES.map((sample, index) => ({
    infoHash: `devhash${String(index).padStart(4, '0')}`,
    name: sample.name,
    size: (index + 3) * 268_435_456,
    percentDone: sample.percent,
    status: sample.status,
    url: sample.url,
    addTime: Math.floor(Date.now() / 1000) - (index + 1) * 7_200,
    lastUpdate: Math.floor(Date.now() / 1000) - index * 60,
    fileId: index % 2 === 0 ? `devfile-${index}` : null,
    wpPathId: '0',
    isDirectory: null
  }))
  const start = (pageNo - 1) * pageSize
  const pageTasks = tasks.slice(start, start + pageSize)
  return {
    page: pageNo,
    pageCount: Math.max(1, Math.ceil(tasks.length / pageSize)),
    count: tasks.length,
    tasks: pageTasks,
    hasMore: start + pageSize < tasks.length
  }
}

const DOWNLOAD_SAMPLES = [
  {
    id: 'dev-download-1',
    fileId: 'dev-file-1',
    fileName: 'sample-video-01.mp4',
    destination: '/Users/demo/Downloads/sample-video-01.mp4',
    status: 'downloading',
    bytesDone: 734_003_200,
    bytesTotal: 1_342_177_280,
    speedBps: 18_432_000,
    createdAt: 1_700_000_000_000,
    error: null
  },
  {
    id: 'dev-download-2',
    fileId: 'dev-file-2',
    fileName: '示例文档-产品说明.pdf',
    destination: '/Users/demo/Downloads/示例文档-产品说明.pdf',
    status: 'paused',
    bytesDone: 1_887_436,
    bytesTotal: 6_291_456,
    speedBps: 0,
    createdAt: 1_700_000_001_000,
    error: null
  },
  {
    id: 'dev-download-3',
    fileId: 'dev-file-3',
    fileName: 'archive-2024.zip',
    destination: '/Users/demo/Downloads/archive-2024.zip',
    status: 'completed',
    bytesDone: 1_073_741_824,
    bytesTotal: 1_073_741_824,
    speedBps: 0,
    createdAt: 1_700_000_002_000,
    error: null
  },
  {
    id: 'dev-download-4',
    fileId: 'dev-file-4',
    fileName: 'sample-video-02.mp4',
    destination: '/Users/demo/Downloads/sample-video-02.mp4',
    status: 'failed',
    bytesDone: 268_435_456,
    bytesTotal: 943_718_400,
    speedBps: 0,
    createdAt: 1_700_000_003_000,
    error: { code: 'DOWNLOAD_FAILED', message: '示例：网络中断，已保留分片' }
  },
  {
    id: 'dev-download-5',
    fileId: 'dev-file-5',
    fileName: 'notes.txt',
    destination: '/Users/demo/Downloads/notes.txt',
    status: 'queued',
    bytesDone: 0,
    bytesTotal: 12_288,
    speedBps: 0,
    createdAt: 1_700_000_004_000,
    error: null
  }
]

const UPLOAD_SAMPLES = [
  {
    id: 'dev-upload-1',
    fileName: 'sample-video-01.mp4',
    relativePath: '示例文件夹/sample-video-01.mp4',
    localPath: '/Users/demo/Documents/示例文件夹/sample-video-01.mp4',
    targetFolderId: '0',
    status: 'uploading',
    bytesDone: 528_482_304,
    bytesTotal: 1_342_177_280,
    speedBps: 18_432_000,
    createdAt: 1_700_000_000_000,
    instant: false,
    error: null
  },
  {
    id: 'dev-upload-2',
    fileName: '季度报表-01.xlsx',
    relativePath: '季度报表-01.xlsx',
    localPath: '/Users/demo/Documents/季度报表-01.xlsx',
    targetFolderId: '0',
    status: 'hashing',
    bytesDone: 0,
    bytesTotal: 2_097_152,
    speedBps: 0,
    createdAt: 1_700_000_001_000,
    instant: false,
    error: null
  },
  {
    id: 'dev-upload-3',
    fileName: '示例图片-风景.jpg',
    relativePath: '示例图片-风景.jpg',
    localPath: '/Users/demo/Documents/示例图片-风景.jpg',
    targetFolderId: '0',
    status: 'completed',
    bytesDone: 4_194_304,
    bytesTotal: 4_194_304,
    speedBps: 0,
    createdAt: 1_700_000_002_000,
    instant: true,
    error: null
  },
  {
    id: 'dev-upload-4',
    fileName: 'demo-presentation.pptx',
    relativePath: '示例文件夹/demo-presentation.pptx',
    localPath: '/Users/demo/Documents/示例文件夹/demo-presentation.pptx',
    targetFolderId: '0',
    status: 'failed',
    bytesDone: 1_048_576,
    bytesTotal: 8_388_608,
    speedBps: 0,
    createdAt: 1_700_000_003_000,
    error: { code: 'UPLOAD_FAILED', message: '示例：上传连接中断' }
  },
  {
    id: 'dev-upload-5',
    fileName: 'notes.txt',
    relativePath: 'notes.txt',
    localPath: '/Users/demo/Documents/notes.txt',
    targetFolderId: '0',
    status: 'queued',
    bytesDone: 0,
    bytesTotal: 12_288,
    speedBps: 0,
    createdAt: 1_700_000_004_000,
    instant: false,
    error: null
  }
]

// ?loginPreview=1 只影响浏览器预览的登录态，用于观察未登录页面布局。
const loginPreview =
  import.meta.env.DEV && new URLSearchParams(window.location.search).has('loginPreview')
// 仅用于浏览器开发样例的二维码错误态，不影响真实 Tauri 登录。
const loginErrorPreview =
  import.meta.env.DEV && new URLSearchParams(window.location.search).has('loginErrorPreview')

function sampleBootstrap() {
  return loginPreview ? { ...bootstrap, authenticated: false, activeAccountId: null } : bootstrap
}

function invoke(command: string, args: Record<string, unknown> = {}): Promise<unknown> {
  switch (command) {
    case 'app_bootstrap':
    case 'save_download_settings':
      return Promise.resolve(sampleBootstrap())
    case 'list_files':
    case 'search_files':
      return Promise.resolve(samplePage(args))
    case 'list_recycle':
      return Promise.resolve(sampleRecyclePage(args))
    case 'offline_quota':
      return Promise.resolve({ count: 500, used: 12, surplus: null })
    case 'list_offline_tasks':
      return Promise.resolve(sampleOfflinePage(args))
    case 'download_snapshot':
      return Promise.resolve(DOWNLOAD_SAMPLES)
    case 'upload_snapshot':
      return Promise.resolve(UPLOAD_SAMPLES)
    case 'saved_accounts':
      return Promise.resolve([
        {
          id: 'preview-account',
          userId: '100000001',
          userName: '示例账号',
          current: !loginPreview,
          needsLogin: loginPreview
        },
        {
          id: 'preview-account-2',
          userId: '100000002',
          userName: '第二个示例账号',
          current: false,
          needsLogin: false
        }
      ])
    case 'user_info':
      return Promise.resolve({
        userId: '100000001',
        userName: '示例用户',
        spaceUsed: 32_212_254_720,
        spaceTotal: 115_343_360_000,
        vipLevelName: '年费 VIP'
      })
    case 'file_detail': {
      const sample = sampleFiles.find((file) => file.id === args.fileId)
      return Promise.resolve({
        id: String(args.fileId ?? ''),
        name: sample?.name ?? '示例文件',
        size: 1024 * 1024,
        isDirectory: sample?.isDirectory ?? null
      })
    }
    case 'analyze_download_speed':
      return Promise.resolve({
        singleSpeed: 524_288_000,
        taskThreads: 0,
        totalSpeed: 5_242_880_000,
        totalThreads: 10
      })
    case 'start_login':
      if (loginErrorPreview) {
        return Promise.reject({ code: 'INVALID_RESPONSE', message: '服务响应格式异常' })
      }
      return Promise.resolve({
        loginId: 1,
        qrDataUrl:
          'data:image/svg+xml;utf8,' +
          encodeURIComponent(
            '<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120"><rect width="120" height="120" fill="#fff"/><rect x="8" y="8" width="30" height="30" fill="#111"/><rect x="82" y="8" width="30" height="30" fill="#111"/><rect x="8" y="82" width="30" height="30" fill="#111"/><rect x="48" y="48" width="24" height="24" fill="#111"/></svg>'
          )
      })
    case 'poll_login':
      return Promise.resolve('waiting')
    case 'plugin:event|listen':
    case 'plugin:event|unlisten':
      return Promise.resolve(null)
    default:
      return Promise.reject({
        code: 'PREVIEW_ONLY',
        message: '浏览器预览模式未连接 Tauri 后端，此操作不可用。'
      })
  }
}

/** 在无 Tauri 环境的开发构建里安装合成 IPC；返回是否已注入。 */
export function installDevPreview(): boolean {
  const internals = window as unknown as {
    __TAURI_INTERNALS__?: {
      invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>
      transformCallback?: (callback: (...args: unknown[]) => void) => number
      unregisterCallback?: (id: number) => void
    }
  }
  if ('__TAURI_INTERNALS__' in window) return false
  let callbackId = 0
  internals.__TAURI_INTERNALS__ = {
    invoke,
    transformCallback: () => {
      callbackId += 1
      return callbackId
    },
    unregisterCallback: () => {}
  }
  return true
}
