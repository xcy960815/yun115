<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import {
  addOfflineBt,
  addOfflineTorrentLocal,
  addOfflineUrls,
  clearOfflineTasks,
  deleteOfflineTask,
  fetchOfflineQuota,
  listOfflineTasks,
  pickTorrentFiles,
  toDesktopError,
  type AddOfflineBtResult,
  type AddOfflineTorrentLocalOutcome,
  type AddOfflineUrlOutcome,
  type DesktopError,
  type OfflineClearFlag,
  type OfflineQuota,
  type OfflineTask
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

const selectedHashes = ref<Set<string>>(new Set())

const selectedTasks = computed(() =>
  tasks.value.filter((task) => selectedHashes.value.has(task.infoHash))
)
const allSelected = computed(
  () =>
    tasks.value.length > 0 && tasks.value.every((task) => selectedHashes.value.has(task.infoHash))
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

function statusLabel(status: number): string {
  if (status === -1) return '失败'
  if (status === 0) return '分配中'
  if (status === 1) return '下载中'
  if (status === 2) return '已完成'
  return `未知(${status})`
}

function toggleSelection(task: OfflineTask) {
  const next = new Set(selectedHashes.value)
  if (next.has(task.infoHash)) next.delete(task.infoHash)
  else next.add(task.infoHash)
  selectedHashes.value = next
}

function toggleSelectAll() {
  if (allSelected.value) selectedHashes.value = new Set()
  else selectedHashes.value = new Set(tasks.value.map((task) => task.infoHash))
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

async function submitBtFromCloud() {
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
  writing.value = true
  writeError.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
  try {
    btResult.value = await addOfflineBt(fileId, wpPathId.value.trim() || '0')
    torrentFileId.value = ''
    await refreshAll()
  } catch (error) {
    const normalized = toDesktopError(error)
    writeError.value = normalized
    await handleAuthError(normalized)
  } finally {
    writing.value = false
  }
}

async function submitBtFromLocal() {
  const gate = liveAccessError()
  if (gate) {
    writeError.value = gate
    return
  }
  writing.value = true
  writeError.value = null
  btResult.value = null
  torrentLocalOutcomes.value = null
  try {
    const paths = await pickTorrentFiles()
    if (!paths || paths.length === 0) return
    const outcomes: AddOfflineTorrentLocalOutcome[] = []
    let succeeded = 0
    for (const path of paths) {
      const outcome = await addOfflineTorrentLocal(path, wpPathId.value.trim() || '0')
      outcomes.push(outcome)
      if (outcome.ok) succeeded += 1
    }
    torrentLocalOutcomes.value = outcomes
    if (succeeded > 0) await refreshAll()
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

function requestClear(flag: OfflineClearFlag) {
  const labels: Record<OfflineClearFlag, string> = {
    done: '已完成',
    failed: '失败',
    all: '全部'
  }
  askConfirm({
    title: `清空${labels[flag]}任务`,
    body:
      flag === 'all'
        ? '确认清空全部云下载任务？进行中的任务也会被清除，此操作不可恢复。'
        : `确认清空所有「${labels[flag]}」状态的云下载任务？此操作不可恢复。`,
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
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="loading || writing || previewLayout"
          @click="refreshAll"
        >
          刷新
        </button>
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="writing || previewLayout"
          @click="requestClear('done')"
        >
          清空已完成…
        </button>
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="writing || previewLayout"
          @click="requestClear('failed')"
        >
          清空失败…
        </button>
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="writing || previewLayout"
          @click="requestClear('all')"
        >
          清空全部…
        </button>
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
          <textarea
            v-model="urlInput"
            rows="5"
            :disabled="writing || previewLayout"
            placeholder="每行一个链接，含 magnet / ed2k"
          />
        </label>
        <label>
          保存到文件夹 ID
          <input
            v-model="wpPathId"
            type="text"
            inputmode="numeric"
            :disabled="writing || previewLayout"
            placeholder="0"
          />
        </label>
        <div class="form-actions">
          <button
            type="submit"
            class="button button--small"
            :disabled="writing || previewLayout || !urlInput.trim()"
          >
            添加链接任务
          </button>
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
        开放接口需网盘内种子的凭证；选择本地 .torrent
        时会先上传到上方保存目录再添加任务。也可直接填写已在网盘中的种子文件
        ID。本页不提供种子内文件预览/勾选（全选下载）。
      </p>
      <form class="setup-form" @submit.prevent="submitBtFromCloud">
        <label>
          网盘种子文件 ID
          <input
            v-model="torrentFileId"
            type="text"
            inputmode="numeric"
            :disabled="writing || previewLayout"
            placeholder="云盘中 .torrent 的文件 ID"
          />
        </label>
        <div class="form-actions">
          <button
            type="submit"
            class="button button--small"
            :disabled="writing || previewLayout || !torrentFileId.trim()"
          >
            用文件 ID 添加 BT
          </button>
          <button
            type="button"
            class="button button--ghost button--small"
            :disabled="writing || previewLayout"
            @click="submitBtFromLocal"
          >
            选择本地 .torrent…
          </button>
        </div>
      </form>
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
      <button
        type="button"
        class="button button--small"
        :disabled="writing"
        @click="requestDeleteSelected(false)"
      >
        删除任务…
      </button>
      <button
        type="button"
        class="button button--ghost button--small"
        :disabled="writing"
        @click="requestDeleteSelected(true)"
      >
        删除任务并删源文件…
      </button>
      <button
        type="button"
        class="button button--ghost button--small"
        :disabled="writing"
        @click="selectedHashes = new Set()"
      >
        取消选择
      </button>
    </section>

    <p v-if="listError" class="error-banner">
      {{ listError.message }}
      <button type="button" class="inline-action" @click="loadTasks(1)">重试</button>
    </p>

    <section class="panel file-panel">
      <div v-if="loading" class="empty-state">正在读取云下载任务…</div>

      <table v-else-if="tasks.length" class="file-table">
        <thead>
          <tr>
            <th scope="col" class="select-col">
              <input
                type="checkbox"
                :checked="allSelected"
                aria-label="选择本页任务"
                @change="toggleSelectAll"
              />
            </th>
            <th scope="col">名称</th>
            <th scope="col">状态</th>
            <th scope="col" class="numeric">进度</th>
            <th scope="col" class="numeric">大小</th>
            <th scope="col">添加时间</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="task in tasks" :key="task.infoHash">
            <td class="select-col">
              <input
                type="checkbox"
                :checked="selectedHashes.has(task.infoHash)"
                :aria-label="`选择 ${task.name || task.infoHash}`"
                @change="toggleSelection(task)"
              />
            </td>
            <td>
              <span class="item-name">{{ task.name || '（未命名任务）' }}</span>
              <div v-if="task.url" class="muted" style="font-size: 0.85em; word-break: break-all">
                {{ task.url }}
              </div>
            </td>
            <td class="muted">{{ statusLabel(task.status) }}</td>
            <td class="numeric">{{ Math.floor(task.percentDone) }}%</td>
            <td class="numeric">{{ task.size > 0 ? formatBytes(task.size) : '—' }}</td>
            <td class="muted">{{ formatDate(task.addTime) }}</td>
          </tr>
        </tbody>
      </table>

      <div v-else class="empty-state">
        <template v-if="previewLayout">
          <strong>界面预览 · 云下载</strong>
          <span
            >预览仅示意布局与操作入口，不会调用 115 接口。登录并配置 app_id 后可添加链接 / BT
            任务、查看配额与列表。</span
          >
        </template>
        <template v-else>
          <strong>暂无云下载任务</strong>
          <span>添加 HTTP(S) / FTP / 磁力 / 电驴链接或 BT 种子后，任务会出现在这里。</span>
        </template>
      </div>

      <footer class="pager">
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="page <= 1 || loading || previewLayout"
          @click="loadTasks(page - 1)"
        >
          上一页
        </button>
        <span class="muted">{{
          count === 0 ? '共 0 项' : `第 ${page} / ${Math.max(pageCount, 1)} 页，共 ${count} 项`
        }}</span>
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="!hasMore || loading || previewLayout"
          @click="loadTasks(page + 1)"
        >
          下一页
        </button>
      </footer>
    </section>
  </main>
</template>
