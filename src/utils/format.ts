export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ${units[unit]}`
}

// 对照 115-Desktop 的列表时间显示：`10-18 17:42`。
export function formatDate(seconds: number | null): string {
  if (seconds === null) return '—'
  const date = new Date(seconds * 1000)
  const pad = (value: number) => String(value).padStart(2, '0')
  return `${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`
}

export function formatRangeLabel(offset: number, shown: number, total: number): string {
  if (total === 0) return '共 0 项'
  if (shown === 0) return `共 ${total} 项`
  return `第 ${offset + 1}–${offset + shown} 项，共 ${total} 项`
}

export function delay(milliseconds: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds))
}
