import { invoke } from '@tauri-apps/api/core'

export interface TrafficUsage {
  app: string
  default_group?: string
  service: string
  purpose: string
  process: string
  path: string
  host: string
  inlet: string
  outlet: string
  outlet_name: string
  chain: string
  evidence: string
  upload: number
  download: number
}

export interface TrafficReport {
  status: {
    started: number
    last_sample: number
    error: string | null
    interval_ms: number
    precision_seconds: number
  }
  rows: TrafficUsage[]
  groups: Record<string, string>
  outlets: [string, string][]
  gaps: [number, number][]
  active_outlets: string[]
}

export const getTrafficStatus = () =>
  invoke<TrafficReport['status'] | null>('traffic_status')

export const getTrafficReport = (start: number, end: number) =>
  invoke<TrafficReport>('traffic_report', { start, end })

export const setTrafficGroup = (apps: string[], name: string | null) =>
  invoke<void>('traffic_set_group', { apps, name })

export const getTrafficAppIcon = (paths: string[]) =>
  invoke<string | null>('traffic_app_icon', { paths })
