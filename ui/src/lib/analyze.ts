import { invoke } from '@tauri-apps/api/core'
import { isTauri } from '@/lib/tauri'

export interface MessageRateStat {
  messageId: number
  name: string
  count: number
  rateHz: number
  lastReceivedMsAgo: number
  lastJson: string
}

export interface LogEntry {
  id: number
  numLogs: number
  lastLogNum: number
  timeUtc: number
  size: number
}

export interface LogDownloadProgress {
  id: number
  totalBytes: number
  receivedBytes: number
  pct: number
  status: string
}

export async function getInspectorStats(): Promise<MessageRateStat[]> {
  if (!isTauri()) return []
  return invoke<MessageRateStat[]>('inspector_stats')
}

export async function getLogsList(): Promise<LogEntry[]> {
  if (!isTauri()) return []
  return invoke<LogEntry[]>('logs_list')
}

export async function startLogDownload(
  id: number,
  size: number,
  destinationPath: string,
): Promise<void> {
  if (!isTauri()) return
  await invoke('logs_download', { id, size, destinationPath })
}

export async function cancelLogDownload(): Promise<void> {
  if (!isTauri()) return
  await invoke('logs_cancel')
}

export async function getLogProgress(): Promise<LogDownloadProgress | null> {
  if (!isTauri()) return null
  return invoke<LogDownloadProgress | null>('logs_progress')
}
