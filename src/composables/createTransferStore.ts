import { onUnmounted, ref, watch, type Ref } from 'vue'
import { toDesktopError, type DesktopError, type UnlistenFn } from '../api'
import { useSession } from './useSession'

export interface TransferTaskBase {
  id: string
  bytesDone: number
  bytesTotal: number
}

export interface TransferStoreConfig<T extends TransferTaskBase> {
  fetchSnapshot: (accountId: string) => Promise<T[]>
  listenProgress: (onEvent: (task: T, accountId: string) => void) => Promise<UnlistenFn>
  cancelTask: (taskId: string, accountId: string) => Promise<T>
  pauseTask: (taskId: string, accountId: string) => Promise<T>
  resumeTask: (taskId: string, accountId: string) => Promise<T>
  retryTask: (taskId: string, accountId: string) => Promise<T>
  clearCompleted: (accountId: string) => Promise<string[]>
  pauseAll: (accountId: string) => Promise<T[]>
  startAll: (accountId: string) => Promise<T[]>
  onAccountReset?: () => void
}

export function taskPercent(task: TransferTaskBase): number {
  if (task.bytesTotal === 0) return 0
  return Math.min(100, Math.round((task.bytesDone / task.bytesTotal) * 100))
}

export function createTransferStore<T extends TransferTaskBase>(config: TransferStoreConfig<T>) {
  const tasks = ref<T[]>([]) as Ref<T[]>
  const error = ref<DesktopError | null>(null)
  const startError = ref<DesktopError | null>(null)

  let stopListening: UnlistenFn | null = null
  let listenerStarted = false
  let snapshotRequest = 0

  function useStore() {
    const { currentAccountId } = useSession()

    function mergeView(task: T, accountId: string | null) {
      if (!accountId || accountId !== currentAccountId.value) return
      const index = tasks.value.findIndex((item) => item.id === task.id)
      if (index >= 0) tasks.value.splice(index, 1, task)
      else tasks.value.push(task)
    }

    async function init() {
      if (listenerStarted) return
      listenerStarted = true
      stopListening = await config.listenProgress(mergeView)
      await syncSnapshot()
    }

    function dispose() {
      stopListening?.()
      stopListening = null
      listenerStarted = false
    }

    async function syncSnapshot() {
      const accountId = currentAccountId.value
      const request = ++snapshotRequest
      error.value = null
      if (!accountId) {
        tasks.value = []
        return
      }
      try {
        const snapshot = await config.fetchSnapshot(accountId)
        if (request === snapshotRequest && accountId === currentAccountId.value) {
          tasks.value = snapshot
        }
      } catch (err) {
        if (request === snapshotRequest && accountId === currentAccountId.value) {
          error.value = toDesktopError(err)
        }
      }
    }

    async function runAccountTask(fn: (accountId: string) => Promise<void>) {
      const accountId = currentAccountId.value
      if (!accountId) return
      error.value = null
      try {
        await fn(accountId)
      } catch (err) {
        if (accountId === currentAccountId.value) error.value = toDesktopError(err)
      }
    }

    async function runSingle(task: T, action: (taskId: string, accountId: string) => Promise<T>) {
      await runAccountTask(async (accountId) => {
        mergeView(await action(task.id, accountId), accountId)
      })
    }

    async function runRemove(action: (accountId: string) => Promise<string[]>): Promise<string[]> {
      const accountId = currentAccountId.value
      if (!accountId) return []
      error.value = null
      try {
        const removed = await action(accountId)
        if (accountId !== currentAccountId.value) return []
        tasks.value = tasks.value.filter((item) => !removed.includes(item.id))
        return removed
      } catch (err) {
        if (accountId === currentAccountId.value) error.value = toDesktopError(err)
        return []
      }
    }

    async function runBatchMerge(action: (accountId: string) => Promise<T[]>) {
      await runAccountTask(async (accountId) => {
        const items = await action(accountId)
        if (accountId !== currentAccountId.value) return
        for (const item of items) mergeView(item, accountId)
      })
    }

    async function runLocalAction(action: () => Promise<void>): Promise<boolean> {
      error.value = null
      try {
        await action()
        return true
      } catch (err) {
        error.value = toDesktopError(err)
        return false
      }
    }

    return {
      tasks,
      error,
      startError,
      mergeView,
      init,
      dispose,
      syncSnapshot,
      cancelFlow: (task: T) => runSingle(task, config.cancelTask),
      pauseFlow: (task: T) => runSingle(task, config.pauseTask),
      resumeFlow: (task: T) => runSingle(task, config.resumeTask),
      retryFlow: (task: T) => runSingle(task, config.retryTask),
      runRemove,
      clearCompletedFlow: () => runRemove(config.clearCompleted),
      pauseAllFlow: () => runBatchMerge(config.pauseAll),
      startAllFlow: () => runBatchMerge(config.startAll),
      runLocalAction
    }
  }

  function useListenerLifecycle() {
    const { init, dispose, syncSnapshot } = useStore()
    const { currentAccountId } = useSession()
    watch(
      currentAccountId,
      () => {
        snapshotRequest += 1
        tasks.value = []
        error.value = null
        startError.value = null
        config.onAccountReset?.()
        void syncSnapshot()
      },
      { flush: 'sync' }
    )
    onUnmounted(dispose)
    return { init }
  }

  return { useStore, useListenerLifecycle }
}
