import { ref, type Ref } from 'vue'

/** Shared NDropdown manual context-menu state used by list pages. */
export function useContextMenu<T>() {
  const ctxMenuShow = ref(false)
  const ctxMenuX = ref(0)
  const ctxMenuY = ref(0)
  const ctxTarget = ref(null) as Ref<T | null>

  function openCtxMenu(event: MouseEvent) {
    ctxMenuX.value = event.clientX
    ctxMenuY.value = event.clientY
    ctxMenuShow.value = true
  }

  function closeCtxMenu() {
    ctxMenuShow.value = false
  }

  function onCtxMenuShowUpdate(show: boolean) {
    ctxMenuShow.value = show
  }

  function onEmptyContextMenu(event: MouseEvent) {
    event.preventDefault()
    ctxTarget.value = null
    openCtxMenu(event)
  }

  function onRowContextMenu(
    event: MouseEvent,
    item: T,
    selection?: {
      isSelected: (item: T) => boolean
      selectOnly: (item: T) => void
    }
  ) {
    event.preventDefault()
    event.stopPropagation()
    if (selection && !selection.isSelected(item)) {
      selection.selectOnly(item)
    }
    ctxTarget.value = item
    openCtxMenu(event)
  }

  return {
    ctxMenuShow,
    ctxMenuX,
    ctxMenuY,
    ctxTarget,
    openCtxMenu,
    closeCtxMenu,
    onCtxMenuShowUpdate,
    onEmptyContextMenu,
    onRowContextMenu
  }
}
