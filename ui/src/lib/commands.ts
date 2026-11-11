import { invoke } from '@tauri-apps/api/core'
import { isTauri } from '@/lib/tauri'
import { isUiError, type UiError } from '@/lib/telemetry'

export { isUiError, type UiError }

export interface CopterModeInfo {
  id: number
  name: string
}

/**
 * All defined ArduCopter flight modes from SPEC 2.4.
 */
export const COPTER_MODES: CopterModeInfo[] = [
  { id: 0, name: 'STABILIZE' },
  { id: 1, name: 'ACRO' },
  { id: 2, name: 'ALT_HOLD' },
  { id: 3, name: 'AUTO' },
  { id: 4, name: 'GUIDED' },
  { id: 5, name: 'LOITER' },
  { id: 6, name: 'RTL' },
  { id: 7, name: 'CIRCLE' },
  { id: 9, name: 'LAND' },
  { id: 11, name: 'DRIFT' },
  { id: 13, name: 'SPORT' },
  { id: 14, name: 'FLIP' },
  { id: 15, name: 'AUTOTUNE' },
  { id: 16, name: 'POSHOLD' },
  { id: 17, name: 'BRAKE' },
  { id: 18, name: 'THROW' },
  { id: 20, name: 'GUIDED_NOGPS' },
  { id: 21, name: 'SMART_RTL' },
  { id: 22, name: 'FLOWHOLD' },
  { id: 23, name: 'FOLLOW' },
  { id: 24, name: 'ZIGZAG' },
  { id: 25, name: 'SYSTEMID' },
  { id: 27, name: 'AUTO_RTL' },
]

export async function cmdArm(force = false): Promise<void> {
  if (!isTauri()) return
  await invoke('cmd_arm', { force })
}

export async function cmdDisarm(force = false): Promise<void> {
  if (!isTauri()) return
  await invoke('cmd_disarm', { force })
}

export async function cmdSetMode(mode: number): Promise<void> {
  if (!isTauri()) return
  await invoke('cmd_set_mode', { mode })
}

export async function cmdTakeoff(alt: number): Promise<void> {
  if (!isTauri()) return
  await invoke('cmd_takeoff', { alt })
}

export async function cmdLand(): Promise<void> {
  if (!isTauri()) return
  await invoke('cmd_land')
}

export async function cmdRtl(): Promise<void> {
  if (!isTauri()) return
  await invoke('cmd_rtl')
}

export async function cmdGoto(lat: number, lon: number, alt: number): Promise<void> {
  if (!isTauri()) return
  await invoke('cmd_goto', { lat, lon, alt })
}

export async function cmdRebootAutopilot(): Promise<void> {
  if (!isTauri()) return
  await invoke('cmd_reboot_autopilot')
}

export async function setAllowBlockedArm(allow: boolean): Promise<void> {
  if (!isTauri()) return
  await invoke('set_allow_blocked_arm', { allow })
}

export async function getAllowBlockedArm(): Promise<boolean> {
  if (!isTauri()) return false
  return invoke<boolean>('get_allow_blocked_arm')
}

export async function getArmBlockers(): Promise<string[]> {
  if (!isTauri()) return []
  return invoke<string[]>('get_arm_blockers')
}
