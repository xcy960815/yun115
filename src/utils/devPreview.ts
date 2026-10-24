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
      ? `${base} ${String.fromCharCode(65 + ((index / 9) % 7))}`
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
  appId: '',
  appIdConfigured: true,
  // 预览态恒为已登录，以便浏览器里直接验证列表布局；真实运行不受影响。
  authenticated: true,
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

function invoke(command: string, args: Record<string, unknown> = {}): Promise<unknown> {
  switch (command) {
    case 'app_bootstrap':
    case 'save_app_id':
    case 'save_download_settings':
      return Promise.resolve(bootstrap)
    case 'list_files':
    case 'search_files':
      return Promise.resolve(samplePage(args))
    case 'list_recycle':
      return Promise.resolve(sampleRecyclePage(args))
    case 'file_detail':
      return Promise.resolve({
        id: String(args.fileId ?? ''),
        name: sampleFiles.find((file) => file.id === args.fileId)?.name ?? '示例文件',
        size: 1024 * 1024
      })
    case 'start_login':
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
