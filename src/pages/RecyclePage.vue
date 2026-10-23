<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import {
  emptyRecycle,
  listRecycle,
  purgeRecycle,
  restoreRecycle,
  toDesktopError,
  type BatchMutationResult,
  type DesktopError,
  type RecycleItem
} from '../api/desktop'
import PreviewBanner from '../components/PreviewBanner.vue'
import { useConfirm } from '../composables/useConfirm'
import { useSession } from '../composables/useSession'
import { formatBytes, formatDate } from '../utils/format'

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

const { authenticated, previewMode, liveAccessError, handleAuthError } = useSession()
const { askConfirm } = useConfirm()

const recycleItems = ref<RecycleItem[]>([])
const recycleCount = ref(0)
const recycleOffset = ref(0)
const recyclePageSize = ref(30)
const recycleHasMore = ref(false)
const recyclePasswordProtected = ref(false)
const recycleLoading = ref(false)
const recycleError = ref<DesktopError | null>(null)
const recycleSelectedIds = ref<Set<string>>(new Set())
let recycleRequest = 0

const writing = ref(false)
const writeError = ref<DesktopError | null>(null)
const mutationNotice = ref<MutationNotice | null>(null)

const recycleSelectedItems = computed(() =>
  recycleItems.value.filter((item) => recycleSelectedIds.value.has(item.id))
)
const allRecycleSelected = computed(
  () =>
    recycleItems.value.length > 0 &&
    recycleItems.value.every((item) => recycleSelectedIds.value.has(item.id))
)

onMounted(() => {
  if (authenticated.value) void loadRecycle(0)
})

watch(authenticated, (value) => {
  if (value) void loadRecycle(0)
})

async function loadRecycle(nextOffset: number) {
  const gate = liveAccessError()
  if (gate) {
    recycleError.value = gate
    return
  }
  const request = ++recycleRequest
  recycleLoading.value = true
  recycleError.value = null
  try {
    const page = await listRecycle({
      offset: nextOffset,
      limit: recyclePageSize.value
    })
    if (request !== recycleRequest) return
    recycleItems.value = page.items
    recycleCount.value = page.count
    recycleOffset.value = page.offset
    recyclePageSize.value = page.limit
    recycleHasMore.value = page.hasMore
    recyclePasswordProtected.value = page.passwordProtected
    recycleSelectedIds.value = new Set()
  } catch (error) {
    if (request !== recycleRequest) return
    const normalized = toDesktopError(error)
    recycleError.value = normalized
    await handleAuthError(normalized)
  } finally {
    if (request === recycleRequest) recycleLoading.value = false
  }
}

function toggleRecycleSelection(item: RecycleItem) {
  const next = new Set(recycleSelectedIds.value)
  if (next.has(item.id)) next.delete(item.id)
  else next.add(item.id)
  recycleSelectedIds.value = next
}

function toggleSelectAllRecycle() {
  if (allRecycleSelected.value) recycleSelectedIds.value = new Set()
  else recycleSelectedIds.value = new Set(recycleItems.value.map((item) => item.id))
}

function closeMutationNotice() {
  mutationNotice.value = null
  writeError.value = null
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

function requestRestoreSelected() {
  if (recycleSelectedItems.value.length === 0) return
  const ids = recycleSelectedItems.value.map((item) => item.id)
  const names = new Map(recycleSelectedItems.value.map((item) => [item.id, item.name]))
  askConfirm({
    title: '还原回收站项目',
    body:
      `确认还原选中的 ${ids.length} 项？` +
      (recyclePasswordProtected.value
        ? ' 当前回收站可能已开启密码保护，开放接口无法提交密码，操作可能失败。'
        : ''),
    confirmLabel: '还原',
    danger: false,
    run: async () => {
      writing.value = true
      writeError.value = null
      mutationNotice.value = null
      try {
        const result = await restoreRecycle(ids)
        applyMutationResult('还原', result, names)
        await loadRecycle(0)
      } finally {
        writing.value = false
      }
    }
  })
}

function requestPurgeSelected() {
  if (recycleSelectedItems.value.length === 0) return
  const ids = recycleSelectedItems.value.map((item) => item.id)
  const names = new Map(recycleSelectedItems.value.map((item) => [item.id, item.name]))
  askConfirm({
    title: '永久删除',
    body:
      `确认永久删除选中的 ${ids.length} 项？此操作不可恢复。` +
      (recyclePasswordProtected.value
        ? ' 当前回收站可能已开启密码保护，开放接口无法提交密码，操作可能失败。'
        : ''),
    confirmLabel: '永久删除',
    danger: true,
    run: async () => {
      writing.value = true
      writeError.value = null
      mutationNotice.value = null
      try {
        const result = await purgeRecycle(ids)
        applyMutationResult('永久删除', result, names)
        await loadRecycle(0)
      } finally {
        writing.value = false
      }
    }
  })
}

function requestEmptyRecycle() {
  askConfirm({
    title: '清空回收站',
    body: '确认清空回收站中的全部项目？此操作不可恢复，会影响回收站内所有文件与文件夹，不只是当前页。',
    confirmLabel: '清空全部',
    danger: true,
    run: async () => {
      writing.value = true
      writeError.value = null
      mutationNotice.value = null
      try {
        await emptyRecycle()
        mutationNotice.value = {
          title: '清空回收站',
          succeeded: 0,
          failures: [],
          unverified: 0,
          note: '清空请求已提交。请刷新回收站核对是否已空。'
        }
        await loadRecycle(0)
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
        <p class="eyebrow">回收站</p>
        <h2>回收站</h2>
      </div>
      <div class="browser-actions">
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="recycleLoading"
          @click="loadRecycle(0)"
        >
          刷新
        </button>
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="writing || recycleLoading || recycleCount === 0"
          @click="requestEmptyRecycle"
        >
          清空回收站…
        </button>
      </div>
    </section>

    <section
      v-if="recycleSelectedItems.length"
      class="batch-bar"
      aria-label="回收站批量操作"
    >
      <span
        >已选 <strong>{{ recycleSelectedItems.length }}</strong> 项</span
      >
      <button
        type="button"
        class="button button--small"
        :disabled="writing"
        @click="requestRestoreSelected"
      >
        还原…
      </button>
      <button
        type="button"
        class="button button--ghost button--small"
        :disabled="writing"
        @click="requestPurgeSelected"
      >
        永久删除…
      </button>
      <button
        type="button"
        class="button button--ghost button--small"
        :disabled="writing"
        @click="recycleSelectedIds = new Set()"
      >
        取消选择
      </button>
    </section>

    <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
    <p v-if="recycleError" class="error-banner">
      {{ recycleError.message }}
      <button type="button" class="inline-action" @click="loadRecycle(0)">重试</button>
    </p>

    <section class="panel file-panel recycle-panel">
      <div class="recycle-toolbar">
        <p class="hint">
          回收站项目通常保留约 15 天。永久删除与清空不可恢复。
          <template v-if="recyclePasswordProtected">
            当前账号可能开启了回收站密码；开放接口无法提交密码，还原/删除可能失败。
          </template>
        </p>
      </div>

      <div v-if="recycleLoading" class="empty-state">正在读取回收站…</div>

      <table v-else-if="recycleItems.length" class="file-table">
        <thead>
          <tr>
            <th scope="col" class="select-col">
              <input
                type="checkbox"
                :checked="allRecycleSelected"
                aria-label="选择本页回收站项目"
                @change="toggleSelectAllRecycle"
              />
            </th>
            <th scope="col">名称</th>
            <th scope="col">类型</th>
            <th scope="col" class="numeric">大小</th>
            <th scope="col">原目录</th>
            <th scope="col">删除时间</th>
            <th scope="col">状态</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="item in recycleItems" :key="item.id">
            <td class="select-col">
              <input
                type="checkbox"
                :checked="recycleSelectedIds.has(item.id)"
                :aria-label="`选择 ${item.name}`"
                @change="toggleRecycleSelection(item)"
              />
            </td>
            <td>
              <span class="item-icon" aria-hidden="true">{{ item.isDirectory ? '▸' : '·' }}</span>
              <span class="item-name">{{ item.name }}</span>
            </td>
            <td class="muted">{{ item.isDirectory ? '文件夹' : '文件' }}</td>
            <td class="numeric">{{ item.isDirectory ? '—' : formatBytes(item.size) }}</td>
            <td class="muted">{{ item.parentName || '—' }}</td>
            <td class="muted">{{ formatDate(item.deletedAt) }}</td>
            <td class="muted">{{ item.status === -1 ? '还原中' : '可还原' }}</td>
          </tr>
        </tbody>
      </table>

      <div v-else class="empty-state">
        <template v-if="previewMode && !authenticated">
          <strong>界面预览 · 回收站</strong>
          <span>示例空态：登录并配置 app_id 后，删除的文件会出现在这里，可在保留期内还原。</span>
        </template>
        <template v-else>
          <strong>回收站为空</strong>
          <span>删除的文件会出现在这里，可在保留期内还原。</span>
        </template>
      </div>

      <footer class="pager">
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="recycleOffset === 0 || recycleLoading"
          @click="loadRecycle(Math.max(0, recycleOffset - recyclePageSize))"
        >
          上一页
        </button>
        <span class="muted">{{
          recycleCount === 0
            ? '共 0 项'
            : `第 ${recycleOffset + 1}–${recycleOffset + recycleItems.length} 项，共 ${recycleCount} 项`
        }}</span>
        <button
          type="button"
          class="button button--ghost button--small"
          :disabled="!recycleHasMore || recycleLoading"
          @click="loadRecycle(recycleOffset + recyclePageSize)"
        >
          下一页
        </button>
      </footer>
    </section>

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
        <li
          v-for="(failure, index) in mutationNotice.failures"
          :key="`${failure.name}-${index}`"
        >
          <span class="batch-failure-name">{{ failure.name }}</span>
          <span class="muted">{{ failure.message }}</span>
        </li>
      </ul>
    </section>
  </main>
</template>
