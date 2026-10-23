import { toDesktopError } from '../api/desktop'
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
  function askConfirm(request: ConfirmRequest) {
    const show = request.danger ? dialog.error : dialog.warning
    show({
      title: request.title,
      content: request.body,
      positiveText: request.confirmLabel,
      negativeText: '取消',
      closable: true,
      maskClosable: false,
      onPositiveClick: () =>
        request
          .run()
          .then(() => true)
          .catch(async (error: unknown) => {
            const normalized = toDesktopError(error)
            message.error(normalized.message)
            const { handleAuthError } = useSession()
            await handleAuthError(normalized)
            return false
          })
    })
  }

  return { askConfirm }
}
