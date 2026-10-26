import { computed, ref, type ComputedRef, type Ref } from 'vue'

/** Shared checkbox selection for list pages (select all / invert / clear). */
export function useRowSelection<T>(items: Ref<T[]> | ComputedRef<T[]>, getId: (item: T) => string) {
  const selectedIds = ref<Set<string>>(new Set()) as Ref<Set<string>>
  const selectedItems = computed(() =>
    items.value.filter((item) => selectedIds.value.has(getId(item)))
  )

  function rowChecked(item: T) {
    return selectedIds.value.has(getId(item))
  }

  function toggleSelected(item: T) {
    const id = getId(item)
    const next = new Set(selectedIds.value)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    selectedIds.value = next
  }

  function selectAllPage() {
    selectedIds.value = new Set(items.value.map(getId))
  }

  function invertSelection() {
    const next = new Set<string>()
    for (const item of items.value) {
      const id = getId(item)
      if (!selectedIds.value.has(id)) next.add(id)
    }
    selectedIds.value = next
  }

  function clearSelection() {
    selectedIds.value = new Set()
  }

  function selectOnly(item: T) {
    selectedIds.value = new Set([getId(item)])
  }

  function isSelected(item: T) {
    return selectedIds.value.has(getId(item))
  }

  return {
    selectedIds,
    selectedItems,
    rowChecked,
    toggleSelected,
    selectAllPage,
    invertSelection,
    clearSelection,
    selectOnly,
    isSelected
  }
}
