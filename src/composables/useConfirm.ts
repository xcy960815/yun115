import { ref } from 'vue'
import { toDesktopError, type DesktopError } from '../api/desktop'
import { useSession } from './useSession'

export type ConfirmRequest = {
  title: string
  body: string
  confirmLabel: string
  danger: boolean
  run: () => Promise<void>
}

const confirmDialog = ref<ConfirmRequest | null>(null)
const confirmBusy = ref(false)
const confirmError = ref<DesktopError | null>(null)

export function useConfirm() {
  function askConfirm(request: ConfirmRequest) {
    confirmError.value = null
    confirmDialog.value = request
  }

  async function runConfirm() {
    const dialog = confirmDialog.value
    if (!dialog || confirmBusy.value) return
    confirmBusy.value = true
    confirmError.value = null
    try {
      await dialog.run()
      confirmDialog.value = null
    } catch (error) {
      const normalized = toDesktopError(error)
      confirmError.value = normalized
      const { handleAuthError } = useSession()
      await handleAuthError(normalized)
    } finally {
      confirmBusy.value = false
    }
  }

  function cancelConfirm() {
    if (confirmBusy.value) return
    confirmDialog.value = null
    confirmError.value = null
  }

  return {
    confirmDialog,
    confirmBusy,
    confirmError,
    askConfirm,
    runConfirm,
    cancelConfirm
  }
}
