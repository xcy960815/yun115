import { computed, onUnmounted, ref, watch } from 'vue'
import { listOfflineTasks, toDesktopError } from '../api'
import { useSession } from './useSession'

const activeCount = ref(0)
const refreshing = ref(false)
let pollTimer: ReturnType<typeof setInterval> | null = null
let generation = 0

const MAX_SCAN_PAGES = 8
const POLL_MS = 30_000

function isActiveStatus(status: number): boolean {
  return status === 0 || status === 1
}

async function refreshActiveCount() {
  const { authenticated, liveAccessError, handleAuthError } = useSession()
  if (!authenticated.value) {
    activeCount.value = 0
    return
  }
  const gate = liveAccessError()
  if (gate) {
    activeCount.value = 0
    return
  }
  const request = ++generation
  refreshing.value = true
  try {
    let page = 1
    let total = 0
    let pageCount = 1
    while (page <= pageCount && page <= MAX_SCAN_PAGES) {
      const result = await listOfflineTasks({ page })
      if (request !== generation) return
      pageCount = Math.max(result.pageCount, 1)
      for (const task of result.tasks) {
        if (isActiveStatus(task.status)) total += 1
      }
      if (!result.hasMore) break
      page += 1
    }
    if (request !== generation) return
    activeCount.value = total
  } catch (error) {
    if (request !== generation) return
    const normalized = toDesktopError(error)
    await handleAuthError(normalized)
  } finally {
    if (request === generation) refreshing.value = false
  }
}

function startPolling() {
  if (pollTimer) return
  pollTimer = setInterval(() => {
    void refreshActiveCount()
  }, POLL_MS)
}

function stopPolling() {
  if (pollTimer) {
    clearInterval(pollTimer)
    pollTimer = null
  }
}

/** 侧栏负责轮询的生命周期；账号变化时只启动一次首轮读取。 */
export function useOfflineActiveCount() {
  const { currentAccountId } = useSession()
  watch(
    currentAccountId,
    (value) => {
      generation += 1
      activeCount.value = 0
      refreshing.value = false
      stopPolling()
      if (value) {
        void refreshActiveCount()
        startPolling()
      }
    },
    { immediate: true }
  )
  onUnmounted(() => {
    generation += 1
    stopPolling()
  })
  return {
    activeCount: computed(() => activeCount.value),
    refreshing: computed(() => refreshing.value),
    refreshActiveCount
  }
}

export function bumpOfflineActiveCount() {
  void refreshActiveCount()
}
