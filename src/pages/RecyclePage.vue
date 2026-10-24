<script setup lang="ts">
import {
  NButton,
  NDataTable,
  NEmpty,
  NSpin,
  type DataTableColumns,
  type DataTableRowKey
} from 'naive-ui'
import { computed, h, onMounted, ref, watch } from 'vue'
import {
  emptyRecycle,
  listRecycle,
  purgeRecycle,
  restoreAllRecycle,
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

const checkedRowKeys = computed<DataTableRowKey[]>({
  get: () => Array.from(recycleSelectedIds.value),
  set: (keys) => {
    recycleSelectedIds.value = new Set(keys.map(String))
  }
})

const recycleColumns = computed<DataTableColumns<RecycleItem>>(() => [
  { type: 'selection', width: 40 },
  {
    title: '名称',
    key: 'name',
    ellipsis: { tooltip: true },
    render(item) {
      return h('span', { class: 'item-name-cell' }, [
        h('span', { class: 'item-icon', 'aria-hidden': 'true' }, item.isDirectory ? '▸' : '·'),
        h('span', { class: 'item-name' }, item.name)
      ])
    }
  },
  {
    title: '类型',
    key: 'type',
    width: 88,
    render(item) {
      return h('span', { class: 'muted' }, item.isDirectory ? '文件夹' : '文件')
    }
  },
  {
    title: '大小',
    key: 'size',
    width: 100,
    align: 'right',
    render(item) {
      return item.isDirectory ? '—' : formatBytes(item.size)
    }
  },
  {
    title: '原目录',
    key: 'parentName',
    ellipsis: { tooltip: true },
    render(item) {
      return h('span', { class: 'muted' }, item.parentName || '—')
    }
  },
  {
    title: '删除时间',
    key: 'deletedAt',
    width: 160,
    render(item) {
      return h('span', { class: 'muted' }, formatDate(item.deletedAt))
    }
  },
  {
    title: '状态',
    key: 'status',
    width: 88,
    render(item) {
      return h('span', { class: 'muted' }, item.status === -1 ? '还原中' : '可还原')
    }
  }
])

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

function requestRestoreAll() {
  askConfirm({
    title: '全部还原',
    body:
      '确认还原回收站内的全部项目？将分页获取完整列表并分批还原到原位置，项目较多时耗时较长。' +
      (recyclePasswordProtected.value
        ? ' 当前回收站可能已开启密码保护，开放接口无法提交密码，操作可能失败。'
        : ''),
    confirmLabel: '全部还原',
    danger: false,
    run: async () => {
      writing.value = true
      writeError.value = null
      mutationNotice.value = null
      try {
        const result = await restoreAllRecycle()
        applyMutationResult(`全部还原（共发现 ${result.discovered} 项）`, result, new Map())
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
        await loadRecycle(0)
        mutationNotice.value = {
          title: '清空回收站',
          succeeded: 0,
          failures: [],
          unverified: 0,
          note:
            recycleCount.value === 0
              ? '已清空并复核为空。'
              : `清空请求已提交，但复核后仍有 ${recycleCount.value} 项，请刷新确认。`
        }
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
        <n-button secondary size="small" :disabled="recycleLoading" @click="loadRecycle(0)">
          刷新
        </n-button>
        <n-button
          secondary
          size="small"
          :disabled="writing || recycleLoading || recycleCount === 0"
          @click="requestRestoreAll"
        >
          全部还原…
        </n-button>
        <n-button
          secondary
          size="small"
          :disabled="writing || recycleLoading || recycleCount === 0"
          @click="requestEmptyRecycle"
        >
          清空回收站…
        </n-button>
      </div>
    </section>

    <section v-if="recycleSelectedItems.length" class="batch-bar" aria-label="回收站批量操作">
      <span
        >已选 <strong>{{ recycleSelectedItems.length }}</strong> 项</span
      >
      <n-button type="primary" size="small" :disabled="writing" @click="requestRestoreSelected">
        还原…
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="requestPurgeSelected">
        永久删除…
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="recycleSelectedIds = new Set()">
        取消选择
      </n-button>
    </section>

    <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
    <p v-if="recycleError" class="error-banner">
      {{ recycleError.message }}
      <n-button text type="primary" @click="loadRecycle(0)">重试</n-button>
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

      <n-spin :show="recycleLoading">
        <n-data-table
          v-if="recycleItems.length"
          :columns="recycleColumns"
          :data="recycleItems"
          :row-key="(row: RecycleItem) => row.id"
          v-model:checked-row-keys="checkedRowKeys"
          :bordered="false"
          :single-line="false"
          size="small"
          :pagination="false"
        />
        <div v-else-if="recycleLoading" class="spin-placeholder" />
        <n-empty v-else class="panel-empty">
          <template #default>
            <strong>{{
              previewMode && !authenticated ? '界面预览 · 回收站' : '回收站为空'
            }}</strong>
            <p class="muted empty-desc">
              {{
                previewMode && !authenticated
                  ? '示例空态：登录并配置 app_id 后，删除的文件会出现在这里，可在保留期内还原。'
                  : '删除的文件会出现在这里，可在保留期内还原。'
              }}
            </p>
          </template>
        </n-empty>
      </n-spin>

      <footer class="pager">
        <n-button
          secondary
          size="small"
          :disabled="recycleOffset === 0 || recycleLoading"
          @click="loadRecycle(Math.max(0, recycleOffset - recyclePageSize))"
        >
          上一页
        </n-button>
        <span class="muted">{{
          recycleCount === 0
            ? '共 0 项'
            : `第 ${recycleOffset + 1}–${recycleOffset + recycleItems.length} 项，共 ${recycleCount} 项`
        }}</span>
        <n-button
          secondary
          size="small"
          :disabled="!recycleHasMore || recycleLoading"
          @click="loadRecycle(recycleOffset + recyclePageSize)"
        >
          下一页
        </n-button>
      </footer>
    </section>

    <section v-if="mutationNotice" class="panel batch-panel" aria-label="写操作结果">
      <header class="download-head">
        <p class="eyebrow">{{ mutationNotice.title }}结果</p>
        <n-button text type="primary" @click="closeMutationNotice">关闭</n-button>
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
  </main>
</template>
