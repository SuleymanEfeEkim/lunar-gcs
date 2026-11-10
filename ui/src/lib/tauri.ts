import { invoke } from '@tauri-apps/api/core'

/** Mirrors `AppInfo` in src-tauri/src/lib.rs. Will be generated (ts-rs/specta) from stage 2 on. */
export interface AppInfo {
  app_version: string
  core_version: string
}

/** True when running inside the Tauri shell (false in plain browser / Vitest). */
export const isTauri = (): boolean => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export async function getAppInfo(): Promise<AppInfo | null> {
  if (!isTauri()) return null
  return invoke<AppInfo>('app_info')
}
