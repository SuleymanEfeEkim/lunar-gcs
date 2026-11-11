import { invoke } from '@tauri-apps/api/core'
import { isTauri } from '@/lib/tauri'

export type PluginState =
  | { type: 'disabled' }
  | { type: 'missingDeps'; detail: string[] }
  | { type: 'error'; detail: string }
  | { type: 'ready' }
  | { type: 'running' }
  | { type: 'waiting'; detail: string[] }
  | { type: 'crashed'; detail: string }

export interface PluginDetail {
  id: string
  name: string
  version: string
  description: string
  authors: string[]
  capabilities: string[]
  dependencies: string[]
  dependents: string[]
  permissions: string[]
  state: PluginState
  enabled: boolean
  path: string
}

export async function getPluginsList(): Promise<PluginDetail[]> {
  if (!isTauri()) return []
  return invoke<PluginDetail[]>('plugins_list')
}

export async function togglePluginEnabled(id: string, enable: boolean): Promise<string[]> {
  if (!isTauri()) return []
  return invoke<string[]>('plugin_enable', { id, enable })
}
