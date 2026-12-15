/** True when the event target is a field that should keep native key behavior. */
export function isEditableKeyboardTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  const tag = target.tagName
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true
  if (target.isContentEditable) return true
  return target.closest('input, textarea, select, [contenteditable="true"]') !== null
}

export interface ListShortcutHandlers {
  isBlocked?: () => boolean
  onRefresh: () => void
  onSelectAll: () => void
  canDelete?: () => boolean
  onDelete?: () => void
}

export function createListKeydownHandler(handlers: ListShortcutHandlers) {
  return (event: KeyboardEvent) => {
    if (handlers.isBlocked?.()) return
    if (event.isComposing || event.defaultPrevented) return
    if (isEditableKeyboardTarget(event.target)) return

    const meta = event.metaKey || event.ctrlKey
    const key = event.key

    if (key === 'F5' || (meta && (key === 'r' || key === 'R'))) {
      event.preventDefault()
      handlers.onRefresh()
      return
    }

    if (meta && (key === 'a' || key === 'A')) {
      event.preventDefault()
      handlers.onSelectAll()
      return
    }

    if ((key === 'Delete' || key === 'Backspace') && handlers.onDelete) {
      if (handlers.canDelete && !handlers.canDelete()) return
      event.preventDefault()
      handlers.onDelete()
    }
  }
}
