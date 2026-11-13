import { onBeforeUnmount, watch } from 'vue'
import { toDesktopError } from '../api'
import { dialog, message } from '../ui/naive'
import { useSession } from './useSession'

export type ConfirmRequest = {
  title: string
  body: string
  confirmLabel: string
  danger: boolean
  run: () => Promise<void>
}

export function useConfirm() {
  const { currentAccountId, liveAccessError } = useSession()
  const dialogs = new Set<{ destroy: () => void }>()
  function closeDialogs() {
    for (const entry of dialogs) entry.destroy()
    dialogs.clear()
  }
  watch(currentAccountId, closeDialogs, { flush: 'sync' })
  onBeforeUnmount(closeDialogs)
  function askConfirm(request: ConfirmRequest) {
    const show = request.danger ? dialog.error : dialog.warning
    const accountId = currentAccountId.value
    const entry = show({
      title: request.title,
      content: request.body,
      positiveText: request.confirmLabel,
      negativeText: '取消',
      closable: true,
      maskClosable: false,
      onPositiveClick: () => {
        if (accountId !== currentAccountId.value || liveAccessError()) return true
        return request
          .run()
          .then(() => true)
          .catch(async (error: unknown) => {
            const normalized = toDesktopError(error)
            message.error(normalized.message)
            const { handleAuthError } = useSession()
            await handleAuthError(normalized)
            return false
          })
      },
      onAfterLeave: () => {
        dialogs.delete(entry)
      }
    })
    dialogs.add(entry)
  }

  return { askConfirm }
}
