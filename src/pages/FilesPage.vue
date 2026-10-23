<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import {
  copyFiles,
  createFolder,
  deleteFiles,
  enqueueUploads,
  expandUploadPaths,
  getFileDetail,
  listFiles,
  moveFiles,
  pickDownloadDirectory,
  pickSaveDestination,
  pickUploadFiles,
  planFolderDownload,
  renameFile,
  searchFiles,
  setStar,
  startBatchDownload,
  startDownload,
  toDesktopError,
  type BatchDownloadOutcome,
  type BatchMutationResult,
  type CloudFile,
  type CloudPath,
  type DesktopError,
  type FileDetail,
  type FileFilter,
  type FileOrder
} from '../api/desktop'
import PreviewBanner from '../components/PreviewBanner.vue'
import { useConfirm } from '../composables/useConfirm'
import { useDownloads } from '../composables/useDownloads'
import { useUploads } from '../composables/useUploads'
import { useSession } from '../composables/useSession'
import { formatBytes, formatDate } from '../utils/format'

interface BatchFailure {
  name: string
  message: string
}
interface BatchNotice {
  added: number
  failures: BatchFailure[]
  truncated: boolean
  note: string | null
}
interface MutationFailure {
  name: string
  message: string
}
interface MutationNotice {
  title: string
  succeeded: number
  failures: MutationFailure[]
  unverified: number
  note: string | null
}
type PendingTransfer = {
  mode: 'move' | 'copy'
  ids: string[]
  names: Map<string, string>
}

const { authenticated, previewMode, liveAccessError, handleAuthError } = useSession()
const { downloadStartError, savingPath, mergeDownloadView } = useDownloads()
const { uploadStartError, mergeUploadView } = useUploads()
const { askConfirm } = useConfirm()

const files = ref<CloudFile[]>([])
const path = ref<CloudPath[]>([])
const count = ref(0)
const offset = ref(0)
const pageSize = ref(50)
const hasMore = ref(false)
const folderId = ref('0')
const order = ref<FileOrder>('file_name')
const ascending = ref(true)
const filter = ref<FileFilter>('all')
const searchInput = ref('')
const searchKeyword = ref('')
const searchActive = ref(false)
const searchInCurrentFolder = ref(true)
const filesLoading = ref(false)
const filesError = ref<DesktopError | null>(null)
let filesRequest = 0

const selected = ref<CloudFile | null>(null)
const detail = ref<FileDetail | null>(null)
const detailLoading = ref(false)
const detailError = ref<DesktopError | null>(null)
let detailRequest = 0

const selectedIds = ref<Set<string>>(new Set())
const batchRunning = ref(false)
const uploadRunning = ref(false)
const dropActive = ref(false)
let dropUnlisten: (() => void) | null = null
const batchError = ref<DesktopError | null>(null)
const batchNotice = ref<BatchNotice | null>(null)
const planningFolderId = ref<string | null>(null)

const newFolderOpen = ref(false)
const newFolderName = ref('')
const writing = ref(false)
const writeError = ref<DesktopError | null>(null)
const mutationNotice = ref<MutationNotice | null>(null)
const pendingTransfer = ref<PendingTransfer | null>(null)
const renameDraft = ref('')

const selectedItems = computed(() => files.value.filter((file) => selectedIds.value.has(file.id)))
const downloadableSelected = computed(() => selectedItems.value.filter((file) => !file.isDirectory))
const allPageItemsSelected = computed(
  () => files.value.length > 0 && files.value.every((file) => selectedIds.value.has(file.id))
)
const currentFolderName = computed(() => {
  if (searchActive.value) return `搜索「${searchKeyword.value}」`
  return path.value[path.value.length - 1]?.name ?? '全部文件'
})
const canGoUp = computed(() => searchActive.value || path.value.length > 1)
const rangeLabel = computed(() => {
  if (count.value === 0) return '共 0 项'
  if (files.value.length === 0) return `共 ${count.value} 项`
  return `第 ${offset.value + 1}–${offset.value + files.value.length} 项，共 ${count.value} 项`
})

onMounted(() => {
  if (authenticated.value) void loadFiles(0)
  void setupDragDropUpload()
})

onUnmounted(() => {
  dropUnlisten?.()
  dropUnlisten = null
  dropActive.value = false
})

watch(authenticated, (value) => {
  if (value) void loadFiles(0)
})

function toggleFileSelection(file: CloudFile) {
  const next = new Set(selectedIds.value)
  if (next.has(file.id)) next.delete(file.id)
  else next.add(file.id)
  selectedIds.value = next
}

function toggleSelectAllFiles() {
  if (allPageItemsSelected.value) selectedIds.value = new Set()
  else selectedIds.value = new Set(files.value.map((file) => file.id))
}

function clearFileSelection() {
  selectedIds.value = new Set()
}

function closeBatchNotice() {
  batchNotice.value = null
  batchError.value = null
}

function closeMutationNotice() {
  mutationNotice.value = null
  writeError.value = null
}

function applyBatchOutcomes(outcomes: BatchDownloadOutcome[]) {
  let added = 0
  const failures: BatchFailure[] = []
  for (const outcome of outcomes) {
    if (outcome.task) {
      mergeDownloadView(outcome.task)
      added += 1
    }
    if (outcome.error) {
      failures.push({
        name: outcome.relativePath,
        message: outcome.error.message
      })
    }
  }
  return { added, failures }
}

async function startBatchDownloadFlow() {
  if (batchRunning.value || planningFolderId.value || downloadableSelected.value.length === 0) {
    return
  }
  const filesToDownload = downloadableSelected.value
  batchRunning.value = true
  batchError.value = null
  batchNotice.value = null
  try {
    const directory = await pickDownloadDirectory()
    if (!directory) return
    const outcomes = await startBatchDownload(
      directory,
      filesToDownload.map((file) => ({
        fileId: file.id,
        relativePath: file.name
      }))
    )
    const result = applyBatchOutcomes(outcomes)
    batchNotice.value = {
      added: result.added,
      failures: result.failures,
      truncated: false,
      note: null
    }
    selectedIds.value = new Set()
  } catch (error) {
    const normalized = toDesktopError(error)
    batchError.value = normalized
    await handleAuthError(normalized)
  } finally {
    batchRunning.value = false
  }
}

async function startFolderDownloadFlow(folder: CloudFile) {
  if (!folder.isDirectory || planningFolderId.value || batchRunning.value) return
  planningFolderId.value = folder.id
  batchError.value = null
  batchNotice.value = null
  try {
    const plan = await planFolderDownload(folder.id)
    if (plan.files.length === 0) {
      batchNotice.value = {
        added: 0,
        failures: [],
        truncated: false,
        note: '该文件夹内没有可下载的文件。'
      }
      return
    }
    const directory = await pickDownloadDirectory()
    if (!directory) return
    const outcomes = await startBatchDownload(
      directory,
      plan.files.map((file) => ({
        fileId: file.fileId,
        relativePath: file.relativePath
      }))
    )
    const result = applyBatchOutcomes(outcomes)
    batchNotice.value = {
      added: result.added,
      failures: result.failures,
      truncated: plan.truncated,
      note: null
    }
  } catch (error) {
    const normalized = toDesktopError(error)
    batchError.value = normalized
    await handleAuthError(normalized)
  } finally {
    planningFolderId.value = null
  }
}

async function startDownloadFlow(file: CloudFile) {
  if (savingPath.value) return
  savingPath.value = true
  downloadStartError.value = null
  try {
    const destination = await pickSaveDestination(file.name)
    if (!destination) return
    mergeDownloadView(await startDownload(file.id, destination))
  } catch (error) {
    downloadStartError.value = toDesktopError(error)
  } finally {
    savingPath.value = false
  }
}

async function loadFiles(nextOffset: number) {
  const gate = liveAccessError()
  if (gate) {
    filesError.value = gate
    return
  }
  const request = ++filesRequest
  filesLoading.value = true
  filesError.value = null
  try {
    const page = searchActive.value
      ? await searchFiles({
          keyword: searchKeyword.value,
          folderId: searchInCurrentFolder.value ? folderId.value : '',
          offset: nextOffset,
          limit: pageSize.value,
          filter: filter.value
        })
      : await listFiles({
          folderId: folderId.value,
          offset: nextOffset,
          limit: pageSize.value,
          order: order.value,
          ascending: ascending.value,
          filter: filter.value
        })
    if (request !== filesRequest) return
    files.value = page.files
    if (!searchActive.value) path.value = page.path
    count.value = page.count
    offset.value = page.offset
    pageSize.value = page.limit
    hasMore.value = page.hasMore
    selected.value = null
    detail.value = null
    selectedIds.value = new Set()
    downloadStartError.value = null
  } catch (error) {
    if (request !== filesRequest) return
    const normalized = toDesktopError(error)
    filesError.value = normalized
    await handleAuthError(normalized)
  } finally {
    if (request === filesRequest) filesLoading.value = false
  }
}

function submitSearch() {
  const keyword = searchInput.value.trim()
  if (!keyword) {
    clearSearch()
    return
  }
  searchKeyword.value = keyword
  searchActive.value = true
  if (filter.value === 'starred') filter.value = 'all'
  void loadFiles(0)
}

function clearSearch() {
  searchInput.value = ''
  searchKeyword.value = ''
  searchActive.value = false
  void loadFiles(0)
}

function reloadFirstPage() {
  void loadFiles(0)
}

function goRoot() {
  folderId.value = '0'
  if (searchActive.value) {
    searchInput.value = ''
    searchKeyword.value = ''
    searchActive.value = false
  }
  void loadFiles(0)
}

function goToPath(item: CloudPath) {
  folderId.value = item.id
  if (searchActive.value) {
    searchInput.value = ''
    searchKeyword.value = ''
    searchActive.value = false
  }
  void loadFiles(0)
}

function goUp() {
  if (searchActive.value) {
    clearSearch()
    return
  }
  if (!canGoUp.value) return
  folderId.value = path.value[path.value.length - 2]?.id ?? '0'
  void loadFiles(0)
}

function activateFile(file: CloudFile) {
  if (file.isDirectory) {
    folderId.value = file.id
    if (searchActive.value) {
      searchInput.value = ''
      searchKeyword.value = ''
      searchActive.value = false
    }
    void loadFiles(0)
    return
  }
  void selectFile(file)
}

async function selectFile(file: CloudFile) {
  selected.value = file
  renameDraft.value = file.name
  detail.value = null
  detailError.value = null
  detailLoading.value = true
  const request = ++detailRequest
  try {
    const response = await getFileDetail(file.id)
    if (request !== detailRequest || selected.value?.id !== file.id) return
    detail.value = response
  } catch (error) {
    if (request !== detailRequest) return
    const normalized = toDesktopError(error)
    detailError.value = normalized
    await handleAuthError(normalized)
  } finally {
    if (request === detailRequest) detailLoading.value = false
  }
}

function closeDetail() {
  detailRequest += 1
  selected.value = null
  detail.value = null
  detailLoading.value = false
  detailError.value = null
  downloadStartError.value = null
  renameDraft.value = ''
}

function toggleOrder() {
  ascending.value = !ascending.value
  reloadFirstPage()
}

function applyMutationResult(
  title: string,
  result: BatchMutationResult,
  names: Map<string, string>
) {
  if (!result.itemized) {
    mutationNotice.value = {
      title,
      succeeded: 0,
      failures: [],
      unverified: result.outcomes.length,
      note: '服务端未返回逐项结果，请刷新后自行核对，不能假定全部成功。'
    }
    return
  }
  const failures: MutationFailure[] = []
  let succeeded = 0
  for (const outcome of result.outcomes) {
    if (outcome.ok) succeeded += 1
    else {
      failures.push({
        name: names.get(outcome.id) ?? '项目',
        message: outcome.error?.message ?? '操作未成功'
      })
    }
  }
  mutationNotice.value = {
    title,
    succeeded,
    failures,
    unverified: 0,
    note: null
  }
}

function openNewFolderForm() {
  const gate = liveAccessError()
  if (gate) {
    filesError.value = gate
    return
  }
  newFolderOpen.value = true
  newFolderName.value = ''
  writeError.value = null
}

async function submitNewFolder() {
  if (writing.value) return
  const name = newFolderName.value.trim()
  if (!name) {
    writeError.value = { code: 'INVALID_NAME', message: '名称无效' }
    return
  }
  writing.value = true
  writeError.value = null
  try {
    await createFolder(folderId.value, name)
    newFolderOpen.value = false
    newFolderName.value = ''
    await loadFiles(0)
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

async function submitRename() {
  if (!selected.value || writing.value) return
  const name = renameDraft.value.trim()
  if (!name || name === selected.value.name) return
  writing.value = true
  writeError.value = null
  try {
    const updated = await renameFile(selected.value.id, name)
    selected.value = {
      ...selected.value,
      name: updated.name || name
    }
    files.value = files.value.map((file) =>
      file.id === selected.value?.id ? { ...file, name: updated.name || name } : file
    )
    renameDraft.value = selected.value.name
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

async function toggleStarFlow() {
  if (!selected.value || writing.value) return
  writing.value = true
  writeError.value = null
  const nextStarred = !selected.value.starred
  try {
    const updated = await setStar(selected.value.id, nextStarred)
    selected.value = { ...selected.value, starred: updated.starred }
    files.value = files.value.map((file) =>
      file.id === selected.value?.id ? { ...file, starred: updated.starred } : file
    )
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

function beginTransfer(mode: 'move' | 'copy') {
  if (selectedItems.value.length === 0 || searchActive.value) return
  const names = new Map(selectedItems.value.map((file) => [file.id, file.name]))
  pendingTransfer.value = {
    mode,
    ids: selectedItems.value.map((file) => file.id),
    names
  }
  writeError.value = null
  mutationNotice.value = null
}

function cancelTransfer() {
  pendingTransfer.value = null
}

async function commitTransferHere() {
  const pending = pendingTransfer.value
  if (!pending || writing.value) return
  writing.value = true
  writeError.value = null
  mutationNotice.value = null
  try {
    const result =
      pending.mode === 'move'
        ? await moveFiles(pending.ids, folderId.value)
        : await copyFiles(pending.ids, folderId.value, false)
    applyMutationResult(pending.mode === 'move' ? '移动' : '复制', result, pending.names)
    pendingTransfer.value = null
    selectedIds.value = new Set()
    await loadFiles(0)
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

function requestDeleteCurrent() {
  if (!selected.value || searchActive.value) return
  selectedIds.value = new Set([selected.value.id])
  requestDeleteSelected()
}

function requestDeleteSelected() {
  if (selectedItems.value.length === 0 || searchActive.value) return
  const ids = selectedItems.value.map((file) => file.id)
  const names = new Map(selectedItems.value.map((file) => [file.id, file.name]))
  const itemCount = ids.length
  askConfirm({
    title: '移入回收站',
    body: `确认将选中的 ${itemCount} 项移入回收站？可在回收站还原。`,
    confirmLabel: '移入回收站',
    danger: true,
    run: async () => {
      writing.value = true
      writeError.value = null
      mutationNotice.value = null
      try {
        const result = await deleteFiles(ids, folderId.value)
        applyMutationResult('删除', result, names)
        selectedIds.value = new Set()
        closeDetail()
        await loadFiles(0)
      } finally {
        writing.value = false
      }
    }
  })
}

async function enqueueLocalPaths(paths: string[]) {
  if (paths.length === 0) return
  const gate = liveAccessError()
  if (gate) {
    uploadStartError.value = gate
    return
  }
  if (searchActive.value) {
    uploadStartError.value = {
      code: 'INVALID_TARGET',
      message: '请先退出搜索，再上传到当前目录。'
    }
    return
  }
  uploadStartError.value = null
  uploadRunning.value = true
  try {
    const expanded = await expandUploadPaths(paths)
    if (expanded.paths.length === 0) {
      batchNotice.value = {
        added: 0,
        failures: [],
        truncated: expanded.truncated,
        note:
          expanded.skipped > 0
            ? `未找到可上传的普通文件（已跳过 ${expanded.skipped} 项）。文件夹会递归展开，符号链接会被跳过。`
            : '未找到可上传的普通文件。'
      }
      return
    }
    const outcomes = await enqueueUploads(folderId.value, expanded.paths)
    let added = 0
    const failures: BatchFailure[] = []
    for (const outcome of outcomes) {
      if (outcome.task) {
        mergeUploadView(outcome.task)
        added += 1
      } else {
        const name = outcome.path.split(/[/\\]/).pop() || outcome.path
        failures.push({
          name,
          message: outcome.error?.message || '加入上传队列失败'
        })
      }
    }
    const notes: string[] = []
    if (added > 0) {
      notes.push(`已加入 ${added} 个上传任务，可在「传输」查看进度。`)
    }
    if (expanded.scannedDirs > 0) {
      notes.push(`已展开 ${expanded.scannedDirs} 个文件夹（上传到当前目录，不保留子目录结构）。`)
    }
    if (expanded.truncated) {
      notes.push('文件较多，本次最多加入 100 个，其余请分批拖放。')
    }
    if (expanded.skipped > 0) {
      notes.push(`已跳过 ${expanded.skipped} 项（符号链接或不可读）。`)
    }
    batchNotice.value = {
      added,
      failures,
      truncated: expanded.truncated,
      note: notes.length > 0 ? notes.join(' ') : null
    }
    if (added > 0) {
      // 秒传可能瞬间完成；短暂后刷新当前目录。
      window.setTimeout(() => {
        void loadFiles(offset.value)
      }, 1200)
    }
  } catch (error) {
    const normalized = toDesktopError(error)
    uploadStartError.value = normalized
    await handleAuthError(normalized)
  } finally {
    uploadRunning.value = false
  }
}

async function uploadLocalFiles() {
  const paths = await pickUploadFiles()
  if (!paths || paths.length === 0) return
  await enqueueLocalPaths(paths)
}

async function setupDragDropUpload() {
  dropUnlisten?.()
  dropUnlisten = null
  dropUnlisten = await getCurrentWebview().onDragDropEvent((event) => {
    const kind = event.payload.type
    if (kind === 'enter' || kind === 'over') {
      if (!previewMode.value && authenticated.value && !searchActive.value) {
        dropActive.value = true
      }
      return
    }
    if (kind === 'leave') {
      dropActive.value = false
      return
    }
    if (kind === 'drop') {
      dropActive.value = false
      if (previewMode.value || !authenticated.value || searchActive.value || uploadRunning.value) {
        return
      }
      const paths = event.payload.paths.filter((item) => item.trim().length > 0)
      void enqueueLocalPaths(paths)
    }
  })
}

function formatSize(file: CloudFile) {
  return file.isDirectory ? '—' : formatBytes(file.size)
}

function typeLabel(file: CloudFile) {
  if (file.isDirectory) return '文件夹'
  if (file.isVideo) return '视频'
  return file.suffix ? file.suffix.toUpperCase() : '文件'
}
</script>

<template>
  <main class="browser-view" :class="{ 'is-drop-target': dropActive }">
    <div v-if="dropActive" class="drop-overlay" aria-live="polite">
      松开以上传到当前目录（文件夹将递归展开为文件）
    </div>
    <PreviewBanner />

    <section class="browser-header">
      <div>
        <p class="eyebrow">云端文件</p>
        <h2>{{ currentFolderName }}</h2>
      </div>
      <div class="browser-actions">
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="!canGoUp || filesLoading"
          @click="goUp"
        >
          上一级
        </button>
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="filesLoading"
          @click="reloadFirstPage"
        >
          刷新
        </button>
        <button
          v-if="!searchActive"
          type="button"
          class="button button--small"
          :disabled="writing || filesLoading || uploadRunning"
          @click="uploadLocalFiles"
        >
          {{ uploadRunning ? '加入上传…' : '上传文件' }}
        </button>
        <button
          v-if="!searchActive"
          type="button"
          class="button button--small"
          :disabled="writing || filesLoading"
          @click="openNewFolderForm"
        >
          新建文件夹
        </button>
      </div>
    </section>

    <nav class="breadcrumbs" aria-label="目录路径">
      <button type="button" @click="goRoot">全部文件</button>
      <template v-if="searchActive">
        <span aria-hidden="true">/</span>
        <span class="breadcrumb-current">搜索结果</span>
      </template>
      <template v-else v-for="item in path" :key="item.id">
        <span aria-hidden="true">/</span>
        <button type="button" @click="goToPath(item)">{{ item.name }}</button>
      </template>
    </nav>

    <section class="toolbar">
      <form class="search-form" @submit.prevent="submitSearch">
        <label class="search-label">
          <span>搜索</span>
          <input
            v-model="searchInput"
            type="search"
            enterkeyhint="search"
            autocomplete="off"
            spellcheck="false"
            placeholder="按文件名搜索…"
            :disabled="filesLoading"
          />
        </label>
        <button type="submit" class="button button--ghost button--small" :disabled="filesLoading">
          搜索
        </button>
        <button
          v-if="searchActive"
          type="button"
          class="button button--ghost button--small"
          :disabled="filesLoading"
          @click="clearSearch"
        >
          清除
        </button>
      </form>
      <label class="search-scope">
        <input
          v-model="searchInCurrentFolder"
          type="checkbox"
          :disabled="filesLoading"
          @change="searchActive && reloadFirstPage()"
        />
        <span>仅当前目录</span>
      </label>
      <label v-if="!searchActive">
        <span>排序</span>
        <select v-model="order" @change="reloadFirstPage">
          <option value="file_name">名称</option>
          <option value="file_size">大小</option>
          <option value="user_utime">修改时间</option>
        </select>
      </label>
      <button
        v-if="!searchActive"
        type="button"
        class="button button--ghost button--small"
        @click="toggleOrder"
      >
        {{ ascending ? '升序 ↑' : '降序 ↓' }}
      </button>
      <label>
        <span>筛选</span>
        <select v-model="filter" @change="reloadFirstPage">
          <option value="all">全部</option>
          <option value="document">文档</option>
          <option value="image">图片</option>
          <option value="video">视频</option>
          <option v-if="!searchActive" value="starred">星标</option>
        </select>
      </label>
      <label>
        <span>每页</span>
        <select v-model.number="pageSize" @change="reloadFirstPage">
          <option :value="20">20</option>
          <option :value="50">50</option>
          <option :value="100">100</option>
        </select>
      </label>
      <span class="count-label">{{ rangeLabel }}</span>
    </section>

    <section v-if="newFolderOpen" class="inline-form-bar" aria-label="新建文件夹">
      <label>
        <span>文件夹名称</span>
        <input
          v-model="newFolderName"
          type="text"
          maxlength="255"
          autocomplete="off"
          spellcheck="false"
          :disabled="writing"
          @keydown.enter.prevent="submitNewFolder"
        />
      </label>
      <button
        type="button"
        class="button button--small"
        :disabled="writing"
        @click="submitNewFolder"
      >
        {{ writing ? '创建中…' : '创建' }}
      </button>
      <button
        type="button"
        class="button button--ghost button--small"
        :disabled="writing"
        @click="newFolderOpen = false"
      >
        取消
      </button>
    </section>

    <section v-if="pendingTransfer" class="batch-bar batch-bar--transfer" aria-label="选择目标目录">
      <span
        >正在{{ pendingTransfer.mode === 'move' ? '移动' : '复制' }}
        <strong>{{ pendingTransfer.ids.length }}</strong> 项。导航到目标目录后点「放到这里」。</span
      >
      <button
        type="button"
        class="button button--small"
        :disabled="writing || searchActive"
        @click="commitTransferHere"
      >
        {{ writing ? '处理中…' : '放到这里' }}
      </button>
      <button
        type="button"
        class="button button--ghost button--small"
        :disabled="writing"
        @click="cancelTransfer"
      >
        取消
      </button>
    </section>

    <section
      v-if="selectedItems.length && !pendingTransfer"
      class="batch-bar"
      aria-label="批量操作"
    >
      <span
        >已选 <strong>{{ selectedItems.length }}</strong> 项<template
          v-if="downloadableSelected.length"
          >（其中 {{ downloadableSelected.length }} 个文件可下载）</template
        ></span
      >
      <button
        v-if="downloadableSelected.length"
        type="button"
        class="button button--small"
        :disabled="batchRunning || planningFolderId !== null || writing"
        @click="startBatchDownloadFlow"
      >
        {{ batchRunning ? '正在加入…' : '下载所选到…' }}
      </button>
      <button
        v-if="!searchActive"
        type="button"
        class="button button--ghost button--small"
        :disabled="writing"
        @click="beginTransfer('move')"
      >
        移动…
      </button>
      <button
        v-if="!searchActive"
        type="button"
        class="button button--ghost button--small"
        :disabled="writing"
        @click="beginTransfer('copy')"
      >
        复制…
      </button>
      <button
        v-if="!searchActive"
        type="button"
        class="button button--ghost button--small"
        :disabled="writing"
        @click="requestDeleteSelected"
      >
        删除…
      </button>
      <button
        type="button"
        class="button button--ghost button--small"
        :disabled="batchRunning || writing"
        @click="clearFileSelection"
      >
        取消选择
      </button>
    </section>

    <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
    <p v-if="filesError" class="error-banner">
      {{ filesError.message }}
      <button type="button" class="inline-action" @click="reloadFirstPage">重试</button>
    </p>

    <div class="browser-body" :class="{ 'browser-body--detail': selected }">
      <section class="panel file-panel">
        <div v-if="filesLoading" class="empty-state">正在读取目录…</div>

        <table v-else-if="files.length" class="file-table">
          <thead>
            <tr>
              <th scope="col" class="select-col">
                <input
                  type="checkbox"
                  :checked="allPageItemsSelected"
                  :disabled="files.length === 0"
                  aria-label="选择本页项目"
                  @change="toggleSelectAllFiles"
                />
              </th>
              <th scope="col">名称</th>
              <th scope="col">类型</th>
              <th scope="col" class="numeric">大小</th>
              <th scope="col">修改时间</th>
              <th scope="col" class="action-col">操作</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="file in files"
              :key="file.id"
              :class="{ 'row--selected': selected?.id === file.id }"
              tabindex="0"
              @click="activateFile(file)"
              @keydown.enter.self="activateFile(file)"
            >
              <td class="select-col" @click.stop>
                <input
                  type="checkbox"
                  :checked="selectedIds.has(file.id)"
                  :aria-label="`选择 ${file.name}`"
                  @change="toggleFileSelection(file)"
                />
              </td>
              <td>
                <span class="item-icon" aria-hidden="true">
                  {{ file.isDirectory ? '▸' : file.isVideo ? '▶' : '·' }}
                </span>
                <span class="item-name">{{ file.name }}</span>
                <span v-if="file.starred" class="star" title="已星标">★</span>
              </td>
              <td class="muted">{{ typeLabel(file) }}</td>
              <td class="numeric">{{ formatSize(file) }}</td>
              <td class="muted">{{ formatDate(file.modifiedAt) }}</td>
              <td class="action-col" @click.stop>
                <button
                  v-if="file.isDirectory"
                  type="button"
                  class="inline-action"
                  :disabled="planningFolderId !== null || batchRunning"
                  @click="startFolderDownloadFlow(file)"
                >
                  {{ planningFolderId === file.id ? '分析中…' : '递归下载…' }}
                </button>
              </td>
            </tr>
          </tbody>
        </table>

        <div v-else class="empty-state">
          <template v-if="previewMode && !authenticated">
            <strong>界面预览 · 文件</strong>
            <span
              >示例空态：真实目录、搜索与下载需填写 app_id
              并登录后可用。可先通过左侧菜单查看云下载、分享、回收站、传输与设置布局。</span
            >
          </template>
          <template v-else>
            <strong>{{ searchActive ? '没有匹配结果' : '此目录为空' }}</strong>
            <span>{{
              searchActive ? '试试其他关键词，或切换「仅当前目录」。' : '没有文件或子文件夹。'
            }}</span>
          </template>
        </div>

        <footer class="pager">
          <button
            type="button"
            class="button button--ghost button--small"
            :disabled="offset === 0 || filesLoading"
            @click="loadFiles(Math.max(0, offset - pageSize))"
          >
            上一页
          </button>
          <span class="muted">{{ rangeLabel }}</span>
          <button
            type="button"
            class="button button--ghost button--small"
            :disabled="!hasMore || filesLoading"
            @click="loadFiles(offset + pageSize)"
          >
            下一页
          </button>
        </footer>
      </section>

      <aside v-if="selected" class="panel detail-panel">
        <button type="button" class="close-button" aria-label="关闭详情" @click="closeDetail">
          ×
        </button>
        <p class="eyebrow">文件详情</p>
        <h3>{{ selected.name }}</h3>
        <dl class="detail-list">
          <div>
            <dt>类型</dt>
            <dd>{{ typeLabel(selected) }}</dd>
          </div>
          <div>
            <dt>大小</dt>
            <dd>{{ formatSize(selected) }}</dd>
          </div>
          <div>
            <dt>修改时间</dt>
            <dd>{{ formatDate(selected.modifiedAt) }}</dd>
          </div>
          <div>
            <dt>星标</dt>
            <dd>{{ selected.starred ? '已星标' : '未星标' }}</dd>
          </div>
        </dl>
        <p v-if="detailLoading" class="hint">正在核对官方详情…</p>
        <p v-else-if="detailError" class="error-banner">{{ detailError.message }}</p>
        <p v-else-if="detail" class="hint">官方详情接口已返回该文件。</p>
        <form class="inline-form" @submit.prevent="submitRename">
          <label>
            <span>重命名</span>
            <input
              v-model="renameDraft"
              type="text"
              maxlength="255"
              autocomplete="off"
              spellcheck="false"
              :disabled="writing || searchActive"
            />
          </label>
          <button
            type="submit"
            class="button button--ghost button--small"
            :disabled="writing || searchActive || renameDraft.trim() === selected.name"
          >
            保存名称
          </button>
        </form>
        <div class="detail-actions">
          <button
            type="button"
            class="button button--ghost button--small"
            :disabled="writing || searchActive"
            @click="toggleStarFlow"
          >
            {{ selected.starred ? '取消星标' : '加星标' }}
          </button>
          <button
            v-if="!selected.isDirectory"
            type="button"
            class="button button--ghost button--small"
            :disabled="savingPath"
            @click="startDownloadFlow(selected)"
          >
            {{ savingPath ? '选择保存位置…' : '下载到…' }}
          </button>
          <button
            v-if="!searchActive"
            type="button"
            class="button button--ghost button--small"
            :disabled="writing"
            @click="requestDeleteCurrent"
          >
            删除…
          </button>
        </div>
        <p v-if="downloadStartError" class="error-banner">
          {{ downloadStartError.message }}
        </p>
        <p v-if="uploadStartError" class="error-banner">
          {{ uploadStartError.message }}
        </p>
      </aside>
    </div>

    <section v-if="mutationNotice" class="panel batch-panel" aria-label="写操作结果">
      <header class="download-head">
        <p class="eyebrow">{{ mutationNotice.title }}结果</p>
        <button type="button" class="inline-action" @click="closeMutationNotice">关闭</button>
      </header>
      <p class="muted batch-summary">
        成功 {{ mutationNotice.succeeded }} 项<template v-if="mutationNotice.failures.length"
          >，失败 {{ mutationNotice.failures.length }} 项</template
        ><template v-if="mutationNotice.unverified"
          >，待核对 {{ mutationNotice.unverified }} 项</template
        >。
      </p>
      <p v-if="mutationNotice.note" class="hint">{{ mutationNotice.note }}</p>
      <ul v-if="mutationNotice.failures.length" class="batch-failure-list">
        <li v-for="(failure, index) in mutationNotice.failures" :key="`${failure.name}-${index}`">
          <span class="batch-failure-name">{{ failure.name }}</span>
          <span class="muted">{{ failure.message }}</span>
        </li>
      </ul>
    </section>

    <section v-if="batchNotice || batchError" class="panel batch-panel" aria-label="批量下载结果">
      <header class="download-head">
        <p class="eyebrow">批量下载</p>
        <button type="button" class="inline-action" @click="closeBatchNotice">关闭</button>
      </header>
      <p v-if="batchError" class="error-banner">{{ batchError.message }}</p>
      <template v-if="batchNotice">
        <p class="muted batch-summary">
          已加入 {{ batchNotice.added }} 个下载任务<template v-if="batchNotice.failures.length"
            >，{{ batchNotice.failures.length }} 个未加入</template
          >。
        </p>
        <p v-if="batchNotice.note" class="muted">{{ batchNotice.note }}</p>
        <p v-if="batchNotice.truncated" class="hint">
          文件夹内文件超过 500 个，本次仅加入前 500 个。
        </p>
        <ul v-if="batchNotice.failures.length" class="batch-failure-list">
          <li v-for="(failure, index) in batchNotice.failures" :key="`${failure.name}-${index}`">
            <span class="batch-failure-name">{{ failure.name }}</span>
            <span class="muted">{{ failure.message }}</span>
          </li>
        </ul>
      </template>
    </section>
  </main>
</template>
