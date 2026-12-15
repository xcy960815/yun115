<script setup lang="ts">
import {
  type DropdownDividerOption,
  type DropdownOption,
  NButton,
  NCheckbox,
  NDropdown,
  NSelect,
  NSpin
} from 'naive-ui'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  emptyRecycle,
  listRecycle,
  purgeRecycle,
  restoreAllRecycle,
  restoreRecycle,
  toDesktopError,
  type DesktopError,
  type RecycleItem
} from '../../api'
import AppIcon from '../../components/AppIcon.vue'
import ListBottomBar from '../../components/ListBottomBar.vue'
import ListEmptyState from '../../components/ListEmptyState/index.vue'
import MutationNoticePanel from '../../components/MutationNoticePanel.vue'
import { useConfirm } from '../../composables/useConfirm'
import { useContextMenu } from '../../composables/useContextMenu'
import { useMutationNotice } from '../../composables/useMutationNotice'
import { useRowSelection } from '../../composables/useRowSelection'
import { useSession } from '../../composables/useSession'
import { formatBytes, formatDate, formatRangeLabel } from '../../utils/format'
import { createListKeydownHandler } from '../../utils/keyboard'

const { authenticated, liveAccessError, handleAuthError } = useSession()
const { askConfirm } = useConfirm()
const { mutationNotice, closeMutationNotice, applyMutationResult } = useMutationNotice()
const router = useRouter()

const recycleItems = ref<RecycleItem[]>([])
const recycleCount = ref(0)
const recycleOffset = ref(0)
const recyclePageSize = ref(30)
const recycleHasMore = ref(false)
const recyclePasswordProtected = ref(false)
const recycleLoading = ref(false)
const recycleError = ref<DesktopError | null>(null)
const writing = ref(false)
let recycleRequest = 0
let failedOffset = 0

const {
  ctxMenuShow,
  ctxMenuX,
  ctxMenuY,
  ctxTarget,
  closeCtxMenu,
  onCtxMenuShowUpdate,
  onEmptyContextMenu,
  onRowContextMenu: openRowCtxMenu
} = useContextMenu<RecycleItem>()

const recyclePageSizeOptions = [20, 30, 50, 100].map((v) => ({ label: String(v), value: v }))

const {
  selectedIds: recycleSelectedIds,
  selectedItems: recycleSelectedItems,
  rowChecked,
  toggleSelected,
  selectAllPage,
  invertSelection,
  clearSelection
} = useRowSelection(recycleItems, (item) => item.id)

const recycleRangeLabel = computed(() =>
  formatRangeLabel(recycleOffset.value, recycleItems.value.length, recycleCount.value)
)

const passwordWarningSuffix = () =>
  recyclePasswordProtected.value
    ? ' 当前回收站可能已开启密码保护，开放接口无法提交密码，操作可能失败。'
    : ''

async function runWrite(action: () => Promise<void>) {
  writing.value = true
  mutationNotice.value = null
  try {
    await action()
  } finally {
    writing.value = false
  }
}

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
    const page = await listRecycle({ offset: nextOffset, limit: recyclePageSize.value })
    if (request !== recycleRequest) return
    recycleItems.value = page.items
    recycleCount.value = page.count
    recycleOffset.value = page.offset
    recyclePageSize.value = page.limit
    recycleHasMore.value = page.hasMore
    recyclePasswordProtected.value = page.passwordProtected
    clearSelection()
  } catch (error) {
    if (request !== recycleRequest) return
    const normalized = toDesktopError(error)
    failedOffset = nextOffset
    recycleError.value = normalized
    await handleAuthError(normalized)
  } finally {
    if (request === recycleRequest) recycleLoading.value = false
  }
}

function retryRecycle() {
  if (recycleError.value && !recycleLoading.value) void loadRecycle(failedOffset)
}

function requestRestoreSelected() {
  if (recycleSelectedItems.value.length === 0) return
  const ids = recycleSelectedItems.value.map((item) => item.id)
  const names = new Map(recycleSelectedItems.value.map((item) => [item.id, item.name]))
  askConfirm({
    title: '还原回收站项目',
    body: `确认还原选中的 ${ids.length} 项？${passwordWarningSuffix()}`,
    confirmLabel: '还原',
    danger: false,
    run: () =>
      runWrite(async () => {
        applyMutationResult('还原', await restoreRecycle(ids), names)
        await loadRecycle(0)
      })
  })
}

function requestRestoreAll() {
  askConfirm({
    title: '全部还原',
    body: `确认还原回收站内的全部项目？将分页获取完整列表并分批还原到原位置，项目较多时耗时较长。${passwordWarningSuffix()}`,
    confirmLabel: '全部还原',
    danger: false,
    run: () =>
      runWrite(async () => {
        const result = await restoreAllRecycle()
        applyMutationResult(`全部还原（共发现 ${result.discovered} 项）`, result, new Map())
        await loadRecycle(0)
      })
  })
}

function requestPurgeSelected() {
  if (recycleSelectedItems.value.length === 0) return
  const ids = recycleSelectedItems.value.map((item) => item.id)
  const names = new Map(recycleSelectedItems.value.map((item) => [item.id, item.name]))
  askConfirm({
    title: '永久删除',
    body: `确认永久删除选中的 ${ids.length} 项？此操作不可恢复。${passwordWarningSuffix()}`,
    confirmLabel: '永久删除',
    danger: true,
    run: () =>
      runWrite(async () => {
        applyMutationResult('永久删除', await purgeRecycle(ids), names)
        await loadRecycle(0)
      })
  })
}

function requestEmptyRecycle() {
  askConfirm({
    title: '清空回收站',
    body: `确认清空回收站中的全部项目？此操作不可恢复，会影响回收站内所有文件与文件夹，不只是当前页。${passwordWarningSuffix()}`,
    confirmLabel: '清空全部',
    danger: true,
    run: () =>
      runWrite(async () => {
        await emptyRecycle()
        await loadRecycle(0)
        mutationNotice.value = {
          title: '清空回收站',
          succeeded: 0,
          failures: [],
          unverified: 0,
          note: recycleError.value
            ? '清空请求已提交，但刷新列表失败，请稍后点击刷新确认。'
            : recycleCount.value === 0
              ? '已清空并复核为空。'
              : `清空请求已提交，但复核后仍有 ${recycleCount.value} 项，请刷新确认。`
        }
      })
  })
}

function jumpToParent(item: RecycleItem) {
  if (item.parentId) void router.push({ name: 'files', query: { folderId: item.parentId } })
}

function parentLabel(item: RecycleItem): string {
  if (item.parentName) return item.parentName
  if (item.parentId === '0') return '根目录'
  return item.parentId ? `目录 ${item.parentId}` : '—'
}

function onRowContextMenu(event: MouseEvent, item: RecycleItem) {
  openRowCtxMenu(event, item, {
    isSelected: (entry) => recycleSelectedIds.value.has(entry.id),
    selectOnly: (entry) => {
      recycleSelectedIds.value = new Set([entry.id])
    }
  })
}

const ctxMenuOptions = computed((): Array<DropdownOption | DropdownDividerOption> => {
  const busy = writing.value || recycleLoading.value
  const items = recycleSelectedItems.value
  const single = items.length === 1 ? items[0] : null
  if (!ctxTarget.value) return [{ label: '刷新', key: 'refresh', disabled: busy }]

  const options: Array<DropdownOption | DropdownDividerOption> = []
  if (items.length > 0) {
    options.push(
      {
        label: items.length > 1 ? `还原所选（${items.length}）…` : '还原…',
        key: 'restore',
        disabled: busy
      },
      {
        label: items.length > 1 ? `永久删除所选（${items.length}）…` : '永久删除…',
        key: 'purge',
        disabled: busy
      }
    )
  }
  if (single?.parentId) {
    options.push(
      { type: 'divider', key: 'd-parent' },
      { label: '打开原位置', key: 'open-parent', disabled: busy }
    )
  }
  options.push(
    { type: 'divider', key: 'd-refresh' },
    { label: '刷新', key: 'refresh', disabled: busy }
  )
  return options
})

function onCtxMenuSelect(key: string | number) {
  closeCtxMenu()
  const single = recycleSelectedItems.value.length === 1 ? recycleSelectedItems.value[0] : null
  const action = String(key)
  if (action === 'restore') requestRestoreSelected()
  else if (action === 'purge') requestPurgeSelected()
  else if (action === 'open-parent') {
    const item = single ?? ctxTarget.value
    if (item) jumpToParent(item)
  } else if (action === 'refresh') void loadRecycle(0)
}

const onRecycleKeydown = createListKeydownHandler({
  onRefresh: () => {
    if (recycleError.value) retryRecycle()
    else if (!recycleLoading.value) void loadRecycle(0)
  },
  onSelectAll: selectAllPage,
  canDelete: () => !writing.value && recycleSelectedItems.value.length > 0,
  onDelete: requestPurgeSelected
})

onMounted(() => {
  if (authenticated.value) void loadRecycle(0)
  window.addEventListener('keydown', onRecycleKeydown)
})

onUnmounted(() => {
  window.removeEventListener('keydown', onRecycleKeydown)
})

watch(authenticated, (value) => {
  if (value) void loadRecycle(0)
})
</script>

<template>
  <main class="files-page">
    <header class="files-title-row">
      <h1>回收站</h1>
      <span class="files-title-caption">文件保留15天后删除</span>
      <div class="files-crumbs-tools">
        <button
          type="button"
          :disabled="recycleLoading || !authenticated"
          title="刷新"
          @click="loadRecycle(0)"
          :class="['files-tool-btn', 'is-icon']"
        >
          <AppIcon name="refresh" />
        </button>
        <button
          type="button"
          :disabled="writing || recycleLoading || recycleCount === 0"
          @click="requestRestoreAll"
          class="files-tool-btn"
        >
          <AppIcon name="restore" />
          全部还原…
        </button>
        <n-button
          type="primary"
          :disabled="writing || recycleLoading || recycleCount === 0"
          @click="requestEmptyRecycle"
        >
          <span class="primary-btn-content">
            <AppIcon name="trash" />
            清空回收站
          </span>
        </n-button>
      </div>
    </header>

    <p v-if="recyclePasswordProtected" style="margin-top: 12px" class="error-banner">
      当前账号可能开启了回收站密码；开放接口无法提交密码，还原/删除可能失败。
    </p>
    <p v-if="recycleError" class="error-banner">
      {{ recycleError.message }}
      <n-button text type="primary" @click="retryRecycle">重试</n-button>
    </p>

    <section v-if="recycleSelectedItems.length" aria-label="回收站批量操作" class="batch-bar">
      <span
        >已选 <strong>{{ recycleSelectedItems.length }}</strong> 项</span
      >
      <n-button type="primary" size="small" :disabled="writing" @click="requestRestoreSelected">
        还原…
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="requestPurgeSelected">
        永久删除…
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="clearSelection">
        取消选择
      </n-button>
    </section>

    <section class="files-table-wrap">
      <n-spin :show="recycleLoading">
        <div
          v-if="recycleItems.length"
          @contextmenu="onEmptyContextMenu"
          class="files-table-scroll"
        >
          <table class="files-table">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th style="width: 110px" class="files-cell-center">大小</th>
                <th style="width: 160px" class="files-cell-center">原位置</th>
                <th style="width: 92px" class="files-cell-center">类型</th>
                <th style="width: 150px" class="files-cell-center">删除时间</th>
                <th style="width: 88px" class="files-cell-center">状态</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="item in recycleItems"
                :key="item.id"
                @contextmenu="onRowContextMenu($event, item)"
                :class="[rowChecked(item) ? 'is-selected' : undefined]"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(item)"
                    :disabled="recycleLoading || writing || !authenticated"
                    @update:checked="() => toggleSelected(item)"
                  />
                </td>
                <td>
                  <span class="files-name-cell">
                    <AppIcon
                      :name="item.isDirectory ? 'folder-filled' : 'file'"
                      :class="item.isDirectory ? 'files-folder-icon' : 'files-file-icon'"
                    />
                    <span :title="item.name" class="item-name">{{ item.name }}</span>
                  </span>
                </td>
                <td :class="['files-cell-center', 'files-cell-num']">
                  {{ item.isDirectory ? '—' : formatBytes(item.size) }}
                </td>
                <td :class="['files-cell-center', 'files-cell-muted']">
                  <button
                    v-if="item.parentId"
                    type="button"
                    :title="`跳转到原位置（${parentLabel(item)}）`"
                    @click="jumpToParent(item)"
                    :class="['files-link-btn', 'recycle-parent-link']"
                  >
                    {{ parentLabel(item) }}
                  </button>
                  <span v-else :title="item.parentName || undefined" class="item-name">{{
                    parentLabel(item)
                  }}</span>
                </td>
                <td :class="['files-cell-center', 'files-cell-muted']">
                  {{ item.isDirectory ? '文件夹' : '文件' }}
                </td>
                <td :class="['files-cell-center', 'files-cell-muted', 'files-cell-num']">
                  {{ formatDate(item.deletedAt) }}
                </td>
                <td :class="['files-cell-center', 'files-cell-muted']">
                  {{ item.status === -1 ? '还原中' : '可还原' }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else-if="recycleLoading" class="spin-placeholder" />
        <ListEmptyState
          v-else
          variant="recycle"
          :title="!authenticated ? '未登录' : '回收站为空'"
          @contextmenu="onEmptyContextMenu"
        >
          <template v-if="!authenticated">登录后可查看回收站中的文件。</template>
          <template v-else>删除的文件会出现在这里，可在保留期内还原。</template>
        </ListEmptyState>
      </n-spin>

      <ListBottomBar
        :select-disabled="recycleLoading || writing || !authenticated || recycleItems.length === 0"
        :summary="recycleRangeLabel"
        :prev-disabled="recycleOffset === 0 || recycleLoading"
        :next-disabled="!recycleHasMore || recycleLoading"
        @select-all="selectAllPage"
        @invert="invertSelection"
        @prev="loadRecycle(Math.max(0, recycleOffset - recyclePageSize))"
        @next="loadRecycle(recycleOffset + recyclePageSize)"
      >
        <span class="files-page-size">
          每页显示
          <n-select
            v-model:value="recyclePageSize"
            :options="recyclePageSizeOptions"
            size="small"
            style="width: 78px"
            :disabled="recycleLoading || !authenticated"
            @update:value="loadRecycle(0)"
          />
        </span>
      </ListBottomBar>
    </section>

    <MutationNoticePanel
      v-if="mutationNotice"
      :notice="mutationNotice"
      hide-empty-summary
      @close="closeMutationNotice"
    />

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
