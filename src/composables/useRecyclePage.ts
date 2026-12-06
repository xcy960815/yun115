import { type DropdownDividerOption, type DropdownOption } from 'naive-ui'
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
} from '../api'
import { useConfirm } from './useConfirm'
import { useContextMenu } from './useContextMenu'
import { useMutationNotice } from './useMutationNotice'
import { useRowSelection } from './useRowSelection'
import { useSession } from './useSession'
import { formatBytes, formatDate } from '../utils/format'
import { isEditableKeyboardTarget } from '../utils/keyboard'

export function useRecyclePage() {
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
  let recycleRequest = 0
  let failedOffset = 0

  const writing = ref(false)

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

  const recyclePageSizeOptions = [
    { label: '20', value: 20 },
    { label: '30', value: 30 },
    { label: '50', value: 50 },
    { label: '100', value: 100 }
  ]

  const {
    selectedIds: recycleSelectedIds,
    selectedItems: recycleSelectedItems,
    rowChecked,
    toggleSelected,
    selectAllPage,
    invertSelection,
    clearSelection
  } = useRowSelection(recycleItems, (item) => item.id)

  const recycleRangeLabel = computed(() => {
    if (recycleCount.value === 0) return '共 0 项'
    if (recycleItems.value.length === 0) return `共 ${recycleCount.value} 项`
    return `第 ${recycleOffset.value + 1}–${recycleOffset.value + recycleItems.value.length} 项，共 ${recycleCount.value} 项`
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
      body:
        `确认还原选中的 ${ids.length} 项？` +
        (recyclePasswordProtected.value
          ? ' 当前回收站可能已开启密码保护，开放接口无法提交密码，操作可能失败。'
          : ''),
      confirmLabel: '还原',
      danger: false,
      run: async () => {
        writing.value = true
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
      body:
        '确认清空回收站中的全部项目？此操作不可恢复，会影响回收站内所有文件与文件夹，不只是当前页。' +
        (recyclePasswordProtected.value
          ? ' 当前回收站可能已开启密码保护，开放接口无法提交密码，操作可能失败。'
          : ''),
      confirmLabel: '清空全部',
      danger: true,
      run: async () => {
        writing.value = true
        mutationNotice.value = null
        try {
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
        } finally {
          writing.value = false
        }
      }
    })
  }

  function onRecycleKeydown(event: KeyboardEvent) {
    if (event.isComposing || event.defaultPrevented) return
    if (isEditableKeyboardTarget(event.target)) return

    const meta = event.metaKey || event.ctrlKey
    const key = event.key

    if (key === 'F5' || (meta && (key === 'r' || key === 'R'))) {
      event.preventDefault()
      if (recycleError.value) retryRecycle()
      else if (!recycleLoading.value) void loadRecycle(0)
      return
    }

    if (meta && (key === 'a' || key === 'A')) {
      event.preventDefault()
      selectAllPage()
      return
    }

    if (key === 'Delete' || key === 'Backspace') {
      if (writing.value || recycleSelectedItems.value.length === 0) return
      event.preventDefault()
      requestPurgeSelected()
    }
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

  function onCtxMenuSelect(key: string | number) {
    closeCtxMenu()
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
  return {
    loadRecycle,
    requestRestoreSelected,
    requestRestoreAll,
    requestPurgeSelected,
    jumpToParent,
    parentLabel,
    requestEmptyRecycle,
    onRowContextMenu,
    onCtxMenuSelect,
    authenticated,
    retryRecycle,
    mutationNotice,
    closeMutationNotice,
    ctxMenuShow,
    ctxMenuX,
    ctxMenuY,
    onCtxMenuShowUpdate,
    onEmptyContextMenu,
    recycleSelectedItems,
    rowChecked,
    toggleSelected,
    selectAllPage,
    invertSelection,
    clearSelection,
    recycleItems,
    recycleCount,
    recycleOffset,
    recyclePageSize,
    recycleHasMore,
    recyclePasswordProtected,
    recycleLoading,
    recycleError,
    writing,
    recyclePageSizeOptions,
    recycleRangeLabel,
    ctxMenuOptions,
    formatBytes,
    formatDate
  }
}
