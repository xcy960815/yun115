<script setup lang="ts">
import {
  NButton,
  NCheckbox,
  NDataTable,
  NEmpty,
  NInput,
  NSpin,
  type DataTableColumns,
  type DataTableRowKey
} from 'naive-ui'
import { computed, h, onMounted, ref, watch } from 'vue'
import {
  addOfflineBt,
  addOfflineUrls,
  cancelOfflineTorrentPreview,
  clearOfflineTasks,
  confirmOfflineTorrentLocal,
  deleteOfflineTask,
  fetchOfflineQuota,
  listOfflineTasks,
  pickTorrentFiles,
  previewOfflineBt,
  previewOfflineTorrentLocal,
  toDesktopError,
  type AddOfflineBtResult,
  type AddOfflineTorrentLocalOutcome,
  type AddOfflineUrlOutcome,
  type DesktopError,
  type OfflineClearFlag,
  type OfflineQuota,
  type OfflineTask,
  type TorrentPreview
} from '../api/desktop'
import PreviewBanner from '../components/PreviewBanner.vue'
import { useConfirm } from '../composables/useConfirm'
import { useSession } from '../composables/useSession'
import { formatBytes, formatDate } from '../utils/format'

const { authenticated, previewMode, liveAccessError, handleAuthError } = useSession()
const { askConfirm } = useConfirm()

const tasks = ref<OfflineTask[]>([])
const page = ref(1)
const pageCount = ref(0)
const count = ref(0)
const hasMore = ref(false)
const loading = ref(false)
const listError = ref<DesktopError | null>(null)
let listRequest = 0

const quota = ref<OfflineQuota | null>(null)
const quotaError = ref<DesktopError | null>(null)

const urlInput = ref('')
const wpPathId = ref('0')
const writing = ref(false)
const writeError = ref<DesktopError | null>(null)
const addOutcomes = ref<AddOfflineUrlOutcome[] | null>(null)

const torrentFileId = ref('')
const btResult = ref<AddOfflineBtResult | null>(null)
const torrentLocalOutcomes = ref<AddOfflineTorrentLocalOutcome[] | null>(null)

type TorrentPreviewSource =
  { kind: 'cloud'; torrentFileId: string } | { kind: 'local'; sessionId: string; path: string }

const torrentPreview = ref<TorrentPreview | null>(null)
const torrentPreviewSource = ref<TorrentPreviewSource | null>(null)
const torrentWanted = ref<Set<number>>(new Set())
const previewingTorrent = ref(false)

const selectedHashes = ref<Set<string>>(new Set())

const selectedTasks = computed(() =>
  tasks.value.filter((task) => selectedHashes.value.has(task.infoHash))
)

const quotaLabel = computed(() => {
  if (!quota.value) return null
  const remaining =
    quota.value.surplus !== null
      ? quota.value.surplus
      : Math.max(0, quota.value.count - quota.value.used)
  return `配额剩 ${remaining} / 总 ${quota.value.count}（已用 ${quota.value.used}）`
})

const previewLayout = computed(() => previewMode.value && !authenticated.value)

const torrentWantedCount = computed(() => torrentWanted.value.size)
const torrentAllSelected = computed(() => {
  const files = torrentPreview.value?.files ?? []
  return files.length > 0 && files.every((file) => torrentWanted.value.has(file.index))
})
const torrentWantedSize = computed(() => {
  const files = torrentPreview.value?.files ?? []
  let total = 0
  for (const file of files) {
    if (torrentWanted.value.has(file.index)) total += file.size
  }
  return total
})

onMounted(() => {
  if (authenticated.value) {
    void refreshAll()
  }
})

watch(authenticated, (value) => {
  if (value) void refreshAll()
})

async function refreshAll() {
  await Promise.all([loadTasks(1), loadQuota()])
}

async function loadQuota() {
  const gate = liveAccessError()
  if (gate) {
    quotaError.value = gate
    return
  }
  quotaError.value = null
  try {
    quota.value = await fetchOfflineQuota()
  } catch (error) {
    const normalized = toDesktopError(error)
    quotaError.value = normalized
    await handleAuthError(normalized)
  }
}

async function loadTasks(nextPage: number) {
  const gate = liveAccessError()
  if (gate) {
    listError.value = gate
    return
  }
  const request = ++listRequest
  loading.value = true
  listError.value = null
  try {
    const result = await listOfflineTasks({ page: nextPage })
    if (request !== listRequest) return
    tasks.value = result.tasks
    page.value = result.page
    pageCount.value = result.pageCount
    count.value = result.count
    hasMore.value = result.hasMore
    selectedHashes.value = new Set()
  } catch (error) {
    if (request !== listRequest) return
    const normalized = toDesktopError(error)
    listError.value = normalized
    await handleAuthError(normalized)
  } finally {
    if (request === listRequest) loading.value = false
  }
}

const checkedRowKeys = computed<DataTableRowKey[]>({
  get: () => Array.from(selectedHashes.value),
  set: (keys) => {
    selectedHashes.value = new Set(keys.map(String))
  }
})

const taskColumns = computed<DataTableColumns<OfflineTask>>(() => [
  { type: 'selection', width: 40 },
  {
    title: '名称',
    key: 'name',
    ellipsis: { tooltip: true },
    render(task) {
      const children = [h('span', { class: 'item-name' }, task.name || '（未命名任务）')]
      if (task.url) {
        children.push(
          h('div', { class: 'muted', style: 'font-size: 0.85em; word-break: break-all' }, task.url)
        )
      }
      return h('div', children)
    }
  },
  {
    title: '状态',
    key: 'status',
    width: 88,
    render(task) {
      return h('span', { class: 'muted' }, statusLabel(task.status))
    }
  },
  {
    title: '进度',
    key: 'percentDone',
    width: 80,
    align: 'right',
    render(task) {
      return `${Math.floor(task.percentDone)}%`
    }
  },
  {
    title: '大小',
    key: 'size',
    width: 100,
    align: 'right',
    render(task) {
      return task.size > 0 ? formatBytes(task.size) : '—'
    }
  },
  {
    title: '添加时间',
    key: 'addTime',
    width: 160,
    render(task) {
      return h('span', { class: 'muted' }, formatDate(task.addTime))
    }
  }
])

function statusLabel(status: number): string {
  if (status === -1) return '失败'
  if (status === 0) return '分配中'
  if (status === 1) return '下载中'
  if (status === 2) return '已完成'
  return `未知(${status})`
}

function parseUrlInput(raw: string): string[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0)
}

async function submitUrls() {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  const urls = parseUrlInput(urlInput.value)
  if (urls.length === 0) {
    writeError.value = { code: 'INVALID_QUERY', message: '请输入至少一个下载链接' }
    return
  }
  writing.value = true
  writeError.value = null
  addOutcomes.value = null
  try {
    const result = await addOfflineUrls(urls, wpPathId.value.trim() || '0')
    addOutcomes.value = result.outcomes
    const succeeded = result.outcomes.filter((item) => item.ok).length
    if (succeeded > 0) {
      urlInput.value = ''
      await refreshAll()
    }
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

function applyTorrentPreview(preview: TorrentPreview, source: TorrentPreviewSource) {
  torrentPreview.value = preview
  torrentPreviewSource.value = source
  const next = new Set<number>()
  for (const file of preview.files) {
    if (file.selected) next.add(file.index)
  }
  // 若接口默认全不选，则预勾选全部，便于一键添加。
  if (next.size === 0) {
    for (const file of preview.files) next.add(file.index)
  }
  torrentWanted.value = next
}

async function clearTorrentPreview() {
  const source = torrentPreviewSource.value
  torrentPreview.value = null
  torrentPreviewSource.value = null
  torrentWanted.value = new Set()
  if (source?.kind === 'local') {
    try {
      await cancelOfflineTorrentPreview()
    } catch {
      // 取消预览失败不影响主流程
    }
  }
}

function toggleTorrentFile(index: number) {
  const next = new Set(torrentWanted.value)
  if (next.has(index)) next.delete(index)
  else next.add(index)
  torrentWanted.value = next
}

function toggleTorrentSelectAll() {
  const files = torrentPreview.value?.files ?? []
  if (torrentAllSelected.value) torrentWanted.value = new Set()
  else torrentWanted.value = new Set(files.map((file) => file.index))
}

async function previewBtFromCloud() {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  const fileId = torrentFileId.value.trim()
  if (!fileId) {
    writeError.value = { code: 'INVALID_QUERY', message: '请填写网盘中的种子文件 ID' }
    return
  }
  previewingTorrent.value = true
  writeError.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
  await clearTorrentPreview()
  try {
    const preview = await previewOfflineBt(fileId)
    applyTorrentPreview(preview, { kind: 'cloud', torrentFileId: fileId })
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    previewingTorrent.value = false
  }
}

async function previewBtFromLocal() {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  previewingTorrent.value = true
  writeError.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
  await clearTorrentPreview()
  try {
    const paths = await pickTorrentFiles()
    const localPath = paths?.[0]
    if (!localPath) return
    const result = await previewOfflineTorrentLocal(localPath, wpPathId.value.trim() || '0')
    applyTorrentPreview(result.preview, {
      kind: 'local',
      sessionId: result.sessionId,
      path: result.path
    })
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    previewingTorrent.value = false
  }
}

async function confirmTorrentAdd() {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  const preview = torrentPreview.value
  const source = torrentPreviewSource.value
  if (!preview || !source) {
    writeError.value = { code: 'INVALID_QUERY', message: '请先解析种子文件列表' }
    return
  }
  const wanted = Array.from(torrentWanted.value).sort((a, b) => a - b)
  if (wanted.length === 0) {
    writeError.value = { code: 'INVALID_QUERY', message: '请至少勾选一个文件' }
    return
  }
  writing.value = true
  writeError.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
  try {
    if (source.kind === 'cloud') {
      btResult.value = await addOfflineBt(
        source.torrentFileId,
        wpPathId.value.trim() || '0',
        wanted
      )
      torrentFileId.value = ''
      await clearTorrentPreview()
      await refreshAll()
    } else {
      const outcome = await confirmOfflineTorrentLocal(source.sessionId, wanted)
      torrentLocalOutcomes.value = [outcome]
      torrentPreviewSource.value = null
      torrentPreview.value = null
      torrentWanted.value = new Set()
      if (outcome.ok) {
        btResult.value = outcome.result
        await refreshAll()
      } else if (outcome.error) {
        writeError.value = outcome.error
      }
    }
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

function requestDeleteSelected(deleteSourceFile: boolean) {
  if (selectedTasks.value.length === 0) return
  const targets = selectedTasks.value.slice()
  askConfirm({
    title: deleteSourceFile ? '删除任务并删除源文件' : '删除云下载任务',
    body:
      `确认删除选中的 ${targets.length} 个任务？` +
      (deleteSourceFile
        ? ' 将同时尝试删除任务对应的云端源文件（若有），此操作不可恢复。'
        : ' 仅移除任务记录，不删除已下载到网盘的文件。'),
    confirmLabel: deleteSourceFile ? '删除任务与源文件' : '删除任务',
    danger: true,
    run: async () => {
      writing.value = true
      writeError.value = null
      try {
        for (const task of targets) {
          await deleteOfflineTask(task.infoHash, deleteSourceFile)
        }
        await loadTasks(1)
      } finally {
        writing.value = false
      }
    }
  })
}

function withFileSuffix(flag: OfflineClearFlag): string {
  return flag === 'doneWithFile' || flag === 'allWithFile' ? '任务对应的云端源文件会一并删除，' : ''
}

function requestClear(flag: OfflineClearFlag) {
  const labels: Record<OfflineClearFlag, string> = {
    done: '已完成',
    failed: '失败',
    inProgress: '进行中',
    all: '全部',
    doneWithFile: '已完成（含源文件）',
    allWithFile: '全部（含源文件）'
  }
  askConfirm({
    title: `清空${labels[flag]}任务`,
    body:
      flag === 'all' || flag === 'allWithFile'
        ? `确认清空全部云下载任务？进行中的任务也会被清除${withFileSuffix(flag)}，此操作不可恢复。`
        : `确认清空所有「${labels[flag]}」状态的云下载任务？${withFileSuffix(flag)}此操作不可恢复。`,
    confirmLabel: `清空${labels[flag]}`,
    danger: true,
    run: async () => {
      writing.value = true
      writeError.value = null
      try {
        await clearOfflineTasks(flag)
        await loadTasks(1)
      } finally {
        writing.value = false
      }
    }
  })
}
</script>

<template>
  <main class="browser-view">
    <PreviewBanner />

    <section class="browser-header">
      <div>
        <p class="eyebrow">云下载</p>
        <h2>离线 / 云下载</h2>
        <p v-if="quotaLabel" class="hint">{{ quotaLabel }}</p>
        <p v-else-if="quotaError" class="hint">配额：{{ quotaError.message }}</p>
      </div>
      <div class="browser-actions">
        <n-button
          secondary
          size="small"
          :disabled="loading || writing || previewLayout"
          @click="refreshAll"
        >
          刷新
        </n-button>
        <n-button
          secondary
          size="small"
          :disabled="writing || previewLayout"
          @click="requestClear('done')"
        >
          清空已完成…
        </n-button>
        <n-button
          secondary
          size="small"
          :disabled="writing || previewLayout"
          @click="requestClear('failed')"
        >
          清空失败…
        </n-button>
        <n-button
          secondary
          size="small"
          :disabled="writing || previewLayout"
          @click="requestClear('inProgress')"
        >
          清空进行中…
        </n-button>
        <n-button
          secondary
          size="small"
          :disabled="writing || previewLayout"
          @click="requestClear('all')"
        >
          清空全部…
        </n-button>
      </div>
    </section>

    <section class="panel file-panel">
      <header class="download-head">
        <p class="eyebrow">添加链接任务</p>
      </header>
      <p class="hint">
        支持 HTTP(S)、FTP、磁力链、电驴链接；多条请换行分隔。保存目录填文件夹 ID，根目录为 0。
      </p>
      <form class="setup-form" @submit.prevent="submitUrls">
        <label>
          下载链接
          <n-input
            v-model:value="urlInput"
            type="textarea"
            :rows="5"
            :disabled="writing || previewLayout"
            placeholder="每行一个链接，含 magnet / ed2k"
          />
        </label>
        <label>
          保存到文件夹 ID
          <n-input
            v-model:value="wpPathId"
            inputmode="numeric"
            :disabled="writing || previewLayout"
            placeholder="0"
          />
        </label>
        <div class="form-actions">
          <n-button
            type="primary"
            size="small"
            attr-type="submit"
            :disabled="writing || previewLayout || !urlInput.trim()"
          >
            添加链接任务
          </n-button>
        </div>
      </form>
      <p v-if="writeError && !torrentLocalOutcomes?.length && !btResult" class="error-banner">
        {{ writeError.message }}
      </p>
      <ul v-if="addOutcomes?.length" class="batch-failure-list" aria-label="链接添加结果">
        <li v-for="(outcome, index) in addOutcomes" :key="`${outcome.url}-${index}`">
          <span class="batch-failure-name">{{ outcome.ok ? '成功' : '失败' }}</span>
          <span class="muted">{{ outcome.url || '（未返回链接）' }}</span>
        </li>
      </ul>
    </section>

    <section class="panel file-panel">
      <header class="download-head">
        <p class="eyebrow">添加 BT / 种子任务</p>
      </header>
      <p class="hint">
        开放接口需网盘内种子的凭证。填写云盘种子文件 ID 或选择本地
        .torrent（会先上传到上方保存目录）后，先解析文件列表并勾选，再添加离线任务。
      </p>
      <form class="setup-form" @submit.prevent="previewBtFromCloud">
        <label>
          网盘种子文件 ID
          <n-input
            v-model:value="torrentFileId"
            inputmode="numeric"
            :disabled="writing || previewingTorrent || previewLayout"
            placeholder="云盘中 .torrent 的文件 ID"
          />
        </label>
        <div class="form-actions">
          <n-button
            type="primary"
            size="small"
            attr-type="submit"
            :disabled="writing || previewingTorrent || previewLayout || !torrentFileId.trim()"
          >
            {{ previewingTorrent ? '正在解析…' : '解析云盘种子' }}
          </n-button>
          <n-button
            secondary
            size="small"
            :disabled="writing || previewingTorrent || previewLayout"
            @click="previewBtFromLocal"
          >
            选择本地 .torrent…
          </n-button>
        </div>
      </form>

      <div v-if="torrentPreview" class="torrent-preview" aria-label="种子文件列表">
        <header class="torrent-preview__head">
          <div>
            <strong>{{ torrentPreview.torrentName || '未命名种子' }}</strong>
            <p class="muted">
              共 {{ torrentPreview.fileCount }} 个文件 ·
              {{ torrentPreview.fileSize > 0 ? formatBytes(torrentPreview.fileSize) : '—' }}
              <template v-if="torrentPreviewSource?.kind === 'local'"> · 本地已暂存 </template>
            </p>
          </div>
          <div class="form-actions">
            <n-button secondary size="small" :disabled="writing" @click="clearTorrentPreview">
              取消
            </n-button>
            <n-button
              type="primary"
              size="small"
              :disabled="writing || torrentWantedCount === 0"
              @click="confirmTorrentAdd"
            >
              {{ writing ? '正在添加…' : '添加所选（' + torrentWantedCount + '）' }}
            </n-button>
          </div>
        </header>
        <p class="hint">
          已选 {{ torrentWantedCount }} 项
          <template v-if="torrentWantedSize > 0"> · {{ formatBytes(torrentWantedSize) }} </template>
        </p>
        <div class="torrent-preview__toolbar">
          <n-checkbox
            class="torrent-preview__all"
            :checked="torrentAllSelected"
            :disabled="writing"
            @update:checked="toggleTorrentSelectAll"
          >
            全选
          </n-checkbox>
        </div>
        <ul class="torrent-file-list">
          <li v-for="file in torrentPreview.files" :key="file.index">
            <label>
              <n-checkbox
                :checked="torrentWanted.has(file.index)"
                :disabled="writing"
                @update:checked="() => toggleTorrentFile(file.index)"
              />
              <span class="torrent-file-list__name">{{
                file.path || `文件 #${file.index + 1}`
              }}</span>
              <span class="muted numeric">{{ file.size > 0 ? formatBytes(file.size) : '—' }}</span>
            </label>
          </li>
        </ul>
      </div>

      <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
      <p v-if="btResult" class="hint">
        已添加「{{ btResult.torrentName || btResult.infoHash }}」（{{ btResult.fileCount }} 个文件）
      </p>
      <ul v-if="torrentLocalOutcomes?.length" class="batch-failure-list" aria-label="种子添加结果">
        <li v-for="(outcome, index) in torrentLocalOutcomes" :key="`${outcome.path}-${index}`">
          <span class="batch-failure-name">{{ outcome.ok ? '成功' : '失败' }}</span>
          <span class="muted">{{
            outcome.result?.torrentName || outcome.path.split(/[/\\]/).pop() || outcome.path
          }}</span>
          <span v-if="outcome.error" class="muted"> — {{ outcome.error.message }}</span>
        </li>
      </ul>
    </section>

    <section v-if="selectedTasks.length" class="batch-bar" aria-label="云下载批量操作">
      <span
        >已选 <strong>{{ selectedTasks.length }}</strong> 项</span
      >
      <n-button
        type="primary"
        size="small"
        :disabled="writing"
        @click="requestDeleteSelected(false)"
      >
        删除任务…
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="requestDeleteSelected(true)">
        删除任务并删源文件…
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="selectedHashes = new Set()">
        取消选择
      </n-button>
    </section>

    <p v-if="listError" class="error-banner">
      {{ listError.message }}
      <n-button text type="primary" @click="loadTasks(1)">重试</n-button>
    </p>

    <section class="panel file-panel">
      <n-spin :show="loading">
        <n-data-table
          v-if="tasks.length"
          :columns="taskColumns"
          :data="tasks"
          :row-key="(row: OfflineTask) => row.infoHash"
          v-model:checked-row-keys="checkedRowKeys"
          :bordered="false"
          :single-line="false"
          size="small"
          :pagination="false"
        />
        <div v-else-if="loading" class="spin-placeholder" />
        <n-empty v-else class="panel-empty">
          <template #default>
            <strong>{{ previewLayout ? '界面预览 · 云下载' : '暂无云下载任务' }}</strong>
            <p class="muted empty-desc">
              {{
                previewLayout
                  ? '预览仅示意布局与操作入口，不会调用 115 接口。登录并配置 app_id 后可添加链接 / BT 任务（含种子内文件勾选）、查看配额与列表。'
                  : '添加 HTTP(S) / FTP / 磁力 / 电驴链接或 BT 种子后，任务会出现在这里。'
              }}
            </p>
          </template>
        </n-empty>
      </n-spin>

      <footer class="pager">
        <n-button
          secondary
          size="small"
          :disabled="page <= 1 || loading || previewLayout"
          @click="loadTasks(page - 1)"
        >
          上一页
        </n-button>
        <span class="muted">{{
          count === 0 ? '共 0 项' : `第 ${page} / ${Math.max(pageCount, 1)} 页，共 ${count} 项`
        }}</span>
        <n-button
          secondary
          size="small"
          :disabled="!hasMore || loading || previewLayout"
          @click="loadTasks(page + 1)"
        >
          下一页
        </n-button>
      </footer>
    </section>
  </main>
</template>
