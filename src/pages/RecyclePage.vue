<script setup lang="ts">
import {
  NButton,
  NCheckbox,
  NDropdown,
  NEmpty,
  NSelect,
  NSpin,
  type DropdownDividerOption,
  type DropdownOption
} from 'naive-ui'
import { computed, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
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

const { authenticated, liveAccessError, handleAuthError } = useSession()
const { askConfirm } = useConfirm()
const router = useRouter()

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

const ctxMenuShow = ref(false)
const ctxMenuX = ref(0)
const ctxMenuY = ref(0)
const ctxTarget = ref<RecycleItem | null>(null)

const recyclePageSizeOptions = [
  { label: '20', value: 20 },
  { label: '30', value: 30 },
  { label: '50', value: 50 },
  { label: '100', value: 100 }
]

const recycleSelectedItems = computed(() =>
  recycleItems.value.filter((item) => recycleSelectedIds.value.has(item.id))
)
const recycleRangeLabel = computed(() => {
  if (recycleCount.value === 0) return '共 0 项'
  return `第 ${recycleOffset.value + 1}–${recycleOffset.value + recycleItems.value.length} 项，共 ${recycleCount.value} 项`
})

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

function rowChecked(item: RecycleItem) {
  return recycleSelectedIds.value.has(item.id)
}

function toggleSelected(item: RecycleItem) {
  const next = new Set(recycleSelectedIds.value)
  if (next.has(item.id)) next.delete(item.id)
  else next.add(item.id)
  recycleSelectedIds.value = next
}

function selectAllPage() {
  recycleSelectedIds.value = new Set(recycleItems.value.map((item) => item.id))
}

function invertSelection() {
  const next = new Set<string>()
  for (const item of recycleItems.value) {
    if (!recycleSelectedIds.value.has(item.id)) next.add(item.id)
  }
  recycleSelectedIds.value = next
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

function jumpToParent(item: RecycleItem) {
  if (!item.parentId) return
  void router.push({ name: 'files', query: { folderId: item.parentId } })
}

function parentLabel(item: RecycleItem): string {
  if (item.parentName) return item.parentName
  if (item.parentId === '0') return '根目录'
  return item.parentId ? `目录 ${item.parentId}` : '—'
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

function openCtxMenu(event: MouseEvent) {
  ctxMenuX.value = event.clientX
  ctxMenuY.value = event.clientY
  ctxMenuShow.value = true
}

function onRowContextMenu(event: MouseEvent, item: RecycleItem) {
  event.preventDefault()
  event.stopPropagation()
  if (!recycleSelectedIds.value.has(item.id)) {
    recycleSelectedIds.value = new Set([item.id])
  }
  ctxTarget.value = item
  openCtxMenu(event)
}

function onEmptyContextMenu(event: MouseEvent) {
  event.preventDefault()
  ctxTarget.value = null
  openCtxMenu(event)
}

const ctxMenuOptions = computed((): Array<DropdownOption | DropdownDividerOption> => {
  const busy = writing.value || recycleLoading.value
  const items = recycleSelectedItems.value
  const single = items.length === 1 ? items[0] : null

  if (!ctxTarget.value) {
    return [{ label: '刷新', key: 'refresh', disabled: busy }]
  }

  const options: Array<DropdownOption | DropdownDividerOption> = []
  if (items.length > 0) {
    options.push({
      label: items.length > 1 ? `还原所选（${items.length}）…` : '还原…',
      key: 'restore',
      disabled: busy
    })
    options.push({
      label: items.length > 1 ? `永久删除所选（${items.length}）…` : '永久删除…',
      key: 'purge',
      disabled: busy
    })
  }

  if (single?.parentId) {
    options.push({ type: 'divider', key: 'd-parent' })
    options.push({
      label: '打开原位置',
      key: 'open-parent',
      disabled: busy
    })
  }

  options.push({ type: 'divider', key: 'd-refresh' })
  options.push({ label: '刷新', key: 'refresh', disabled: busy })
  return options
})

function onCtxMenuShowUpdate(show: boolean) {
  ctxMenuShow.value = show
}

function onCtxMenuSelect(key: string | number) {
  ctxMenuShow.value = false
  const action = String(key)
  const single = recycleSelectedItems.value.length === 1 ? recycleSelectedItems.value[0] : null

  switch (action) {
    case 'restore':
      requestRestoreSelected()
      break
    case 'purge':
      requestPurgeSelected()
      break
    case 'open-parent': {
      const item = single ?? ctxTarget.value
      if (item) jumpToParent(item)
      break
    }
    case 'refresh':
      void loadRecycle(0)
      break
    default:
      break
  }
}
</script>

<template>
  <main class="files-page">
    <header class="files-title-row">
      <h1>回收站</h1>
      <span class="files-title-caption">文件保留15天后删除</span>
      <div class="files-crumbs-tools">
        <button
          type="button"
          class="files-tool-btn is-icon"
          :disabled="recycleLoading"
          title="刷新"
          @click="loadRecycle(0)"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M19 12a7 7 0 1 1-2.05-4.95M19 4v3.5h-3.5"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
        <button
          type="button"
          class="files-tool-btn"
          :disabled="writing || recycleLoading || recycleCount === 0"
          @click="requestRestoreAll"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M4.5 12a7.5 7.5 0 1 1 2.2 5.3M4.5 12V7.5m0 4.5H9"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          全部还原…
        </button>
        <n-button
          type="primary"
          :disabled="writing || recycleLoading || recycleCount === 0"
          @click="requestEmptyRecycle"
        >
          <span class="primary-btn-content">
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
            清空回收站
          </span>
        </n-button>
      </div>
    </header>

    <p v-if="recyclePasswordProtected" class="error-banner" style="margin-top: 12px">
      当前账号可能开启了回收站密码；开放接口无法提交密码，还原/删除可能失败。
    </p>
    <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
    <p v-if="recycleError" class="error-banner">
      {{ recycleError.message }}
      <n-button text type="primary" @click="loadRecycle(0)">重试</n-button>
    </p>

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

    <section class="files-table-wrap">
      <n-spin :show="recycleLoading">
        <div
          v-if="recycleItems.length"
          class="files-table-scroll"
          @contextmenu="onEmptyContextMenu"
        >
          <table class="files-table">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th class="files-cell-center" style="width: 110px">大小</th>
                <th class="files-cell-center" style="width: 160px">原位置</th>
                <th class="files-cell-center" style="width: 92px">类型</th>
                <th class="files-cell-center" style="width: 150px">删除时间</th>
                <th class="files-cell-center" style="width: 88px">状态</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="item in recycleItems"
                :key="item.id"
                :class="{ 'is-selected': rowChecked(item) }"
                @contextmenu="onRowContextMenu($event, item)"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(item)"
                    :disabled="recycleLoading"
                    @update:checked="() => toggleSelected(item)"
                  />
                </td>
                <td>
                  <span class="files-name-cell">
                    <svg
                      v-if="item.isDirectory"
                      class="files-folder-icon"
                      viewBox="0 0 24 24"
                      aria-hidden="true"
                    >
                      <path
                        d="M3 6.9c0-.9.7-1.6 1.6-1.6h4.2c.5 0 1 .23 1.3.63l1 1.27h8.3c.9 0 1.6.7 1.6 1.6v1.3H3V6.9Z"
                        fill="#f0a53a"
                      />
                      <path
                        d="M3 9.8h18v7.6c0 .9-.7 1.6-1.6 1.6H4.6c-.9 0-1.6-.7-1.6-1.6V9.8Z"
                        fill="#ffcd4d"
                      />
                    </svg>
                    <svg
                      v-else
                      class="files-file-icon"
                      viewBox="0 0 24 24"
                      fill="none"
                      aria-hidden="true"
                    >
                      <path
                        d="M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linejoin="round"
                      />
                      <path d="M13.5 3.5V8H18" stroke="currentColor" stroke-width="1.6" />
                    </svg>
                    <span class="item-name" :title="item.name">{{ item.name }}</span>
                  </span>
                </td>
                <td class="files-cell-center files-cell-num">
                  {{ item.isDirectory ? '—' : formatBytes(item.size) }}
                </td>
                <td class="files-cell-center files-cell-muted">
                  <button
                    v-if="item.parentId"
                    type="button"
                    class="files-link-btn recycle-parent-link"
                    :title="`跳转到原位置（${parentLabel(item)}）`"
                    @click="jumpToParent(item)"
                  >
                    {{ parentLabel(item) }}
                  </button>
                  <span v-else class="item-name" :title="item.parentName || undefined">{{
                    parentLabel(item)
                  }}</span>
                </td>
                <td class="files-cell-center files-cell-muted">
                  {{ item.isDirectory ? '文件夹' : '文件' }}
                </td>
                <td class="files-cell-center files-cell-muted files-cell-num">
                  {{ formatDate(item.deletedAt) }}
                </td>
                <td class="files-cell-center files-cell-muted">
                  {{ item.status === -1 ? '还原中' : '可还原' }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else-if="recycleLoading" class="spin-placeholder" />
        <n-empty v-else class="panel-empty" @contextmenu="onEmptyContextMenu">
          <template #default>
            <strong>{{ !authenticated ? '未登录' : '回收站为空' }}</strong>
            <p class="muted empty-desc">
              {{
                !authenticated
                  ? '登录后可查看回收站中的文件。'
                  : '删除的文件会出现在这里，可在保留期内还原。'
              }}
            </p>
          </template>
        </n-empty>
      </n-spin>

      <footer class="files-bottom-bar">
        <button
          type="button"
          class="files-link-btn"
          :disabled="recycleLoading || recycleItems.length === 0"
          @click="selectAllPage"
        >
          全选
        </button>
        <button
          type="button"
          class="files-link-btn"
          :disabled="recycleLoading || recycleItems.length === 0"
          @click="invertSelection"
        >
          反选
        </button>
        <span class="files-count">{{ recycleRangeLabel }}</span>
        <div class="files-bottom-right">
          <button
            type="button"
            class="page-step"
            :disabled="recycleOffset === 0 || recycleLoading"
            title="上一页"
            @click="loadRecycle(Math.max(0, recycleOffset - recyclePageSize))"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m14 6-6 6 6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
          <button
            type="button"
            class="page-step"
            :disabled="!recycleHasMore || recycleLoading"
            title="下一页"
            @click="loadRecycle(recycleOffset + recyclePageSize)"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m10 6 6 6-6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
          <span class="files-page-size">
            每页显示
            <n-select
              v-model:value="recyclePageSize"
              :options="recyclePageSizeOptions"
              size="small"
              style="width: 78px"
              @update:value="loadRecycle(0)"
            />
          </span>
        </div>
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

    <n-dropdown
      placement="bottom-start"
      trigger="manual"
      :x="ctxMenuX"
      :y="ctxMenuY"
      :show="ctxMenuShow"
      :options="ctxMenuOptions"
      @select="onCtxMenuSelect"
      @update:show="onCtxMenuShowUpdate"
    />
  </main>
</template>
