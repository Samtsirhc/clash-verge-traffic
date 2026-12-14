import type { TrafficUsage } from './traffic-bindings'

export * from './traffic-bindings'

export function trafficOutlets(items: TrafficUsage[]) {
  const groups = new Map<string, TrafficUsage[]>()
  for (const row of items) {
    const group = groups.get(row.outlet)
    if (group) group.push(row)
    else groups.set(row.outlet, [row])
  }
  return [...groups]
    .map(([key, rows]) => ({ key, items: rows, first: rows[0] }))
    .sort(
      (a, b) =>
        b.items.reduce((n, r) => n + r.upload + r.download, 0) -
        a.items.reduce((n, r) => n + r.upload + r.download, 0),
    )
}

export const trafficBytes = (bytes: number) => {
  if (bytes < 1000) return `${bytes} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let amount = bytes / 1000
  let unit = 0
  while (amount >= 1000 && unit < units.length - 1) {
    amount /= 1000
    unit++
  }
  return `${amount.toFixed(2)} ${units[unit]}`
}

export function trafficRange(
  period: string,
  now: number,
  from: string,
  to: string,
) {
  if (period === 'custom') return [Date.parse(from), Date.parse(to)]
  if (period === 'today') {
    const midnight = new Date(now)
    midnight.setHours(0, 0, 0, 0)
    return [midnight.getTime(), now]
  }
  return [now - Number(period) * 86400000, now]
}

export const trafficLabel = (value: string) =>
  ({
    unknown: '未识别',
    WeChat: '微信',
    'unknown-proxy': '未归属代理',
    direct: '直连',
  })[value] ?? value

export const evidenceLabel = (value: string) =>
  ({
    'builtin-path-v1': '内置规则：进程与安装路径',
    'process-path': '按进程与路径识别',
    'process-only': '仅有进程名称',
    'shared-host': '共享组件：内部来源待确认',
  })[value] ?? value
