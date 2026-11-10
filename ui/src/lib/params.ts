import { invoke } from '@tauri-apps/api/core'
import { isTauri } from '@/lib/tauri'
import { isUiError, type UiError } from '@/lib/telemetry'

export { isUiError, type UiError }

export interface ParamMetadata {
  name: string
  humanName?: string | null
  documentation?: string | null
  user?: string | null
  units?: string | null
  range?: [number, number] | null
  values?: [number, string][]
  bitmask?: [number, string][]
  rebootRequired?: boolean
}

export interface UiParam {
  name: string
  value: number
  rawF32: number
  paramType: number
  index: number
  isProtected: boolean
  metadata?: ParamMetadata | null
}

export type ParamPullStatus =
  | { status: 'idle' }
  | { status: 'pulling'; received: number; total: number }
  | { status: 'complete'; total: number }
  | { status: 'incomplete'; received: number; total: number; missing: number[] }

export type FailsafeSeverity = 'danger' | 'warn' | 'info'

export interface FailsafeIssue {
  param: string
  currentValue: number
  severity: FailsafeSeverity
  messageTr: string
}

export interface ParamDiff {
  name: string
  currentValue: number | null
  fileValue: number
  isProtected: boolean
}

export async function pullParams(): Promise<void> {
  if (!isTauri()) return
  await invoke('params_pull')
}

export async function getAllParams(): Promise<UiParam[]> {
  if (!isTauri()) return []
  return invoke<UiParam[]>('params_get_all')
}

export async function setParam(
  name: string,
  value: number,
  confirmCritical = false,
): Promise<UiParam> {
  if (!isTauri()) {
    return {
      name,
      value,
      rawF32: value,
      paramType: 9, // REAL32
      index: 0,
      isProtected: false,
    }
  }
  return invoke<UiParam>('params_set', { name, value, confirmCritical })
}

export async function getFailsafeIssues(): Promise<FailsafeIssue[]> {
  if (!isTauri()) return []
  return invoke<FailsafeIssue[]>('params_failsafe_issues')
}

export async function getParamStatus(): Promise<ParamPullStatus> {
  if (!isTauri()) return { status: 'idle' }
  return invoke<ParamPullStatus>('params_status')
}

export async function diffParamsFile(fileContent: string): Promise<ParamDiff[]> {
  if (!isTauri()) return []
  return invoke<ParamDiff[]>('params_diff', { fileContent })
}

export async function diffParamsCache(): Promise<ParamDiff[]> {
  if (!isTauri()) return []
  return invoke<ParamDiff[]>('params_diff_cache')
}

export async function exportParamFile(): Promise<string> {
  if (!isTauri()) return ''
  return invoke<string>('params_export_param_file')
}

export function downloadParamBlob(content: string, filename = 'parameters.param'): void {
  const blob = new Blob([content], { type: 'text/plain;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
  URL.revokeObjectURL(url)
}

/**
 * Format parameter value for UI display: integer types without decimals (SPEC 2.6).
 */
export function formatParamValue(value: number, paramType?: number): string {
  // Integer types (1..8 = UINT8..INT64) or values that are exact whole numbers
  if (paramType !== undefined && paramType >= 1 && paramType <= 8) {
    return Math.round(value).toString()
  }
  if (Number.isInteger(value)) {
    return value.toString()
  }
  // Floating point: keep clean precision
  return Number(value.toFixed(6)).toString()
}
