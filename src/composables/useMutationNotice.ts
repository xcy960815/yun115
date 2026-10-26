import { ref } from 'vue'
import type { BatchMutationResult, DesktopError } from '../api/desktop'

export interface MutationFailure {
  name: string
  message: string
}

export interface MutationNotice {
  title: string
  succeeded: number
  failures: MutationFailure[]
  unverified: number
  note: string | null
}

/** Shared batch-mutation result panel used by files / recycle write flows. */
export function useMutationNotice() {
  const writeError = ref<DesktopError | null>(null)
  const mutationNotice = ref<MutationNotice | null>(null)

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

  return {
    writeError,
    mutationNotice,
    closeMutationNotice,
    applyMutationResult
  }
}
