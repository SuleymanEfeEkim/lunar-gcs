import { invoke } from '@tauri-apps/api/core'
import { isTauri } from '@/lib/tauri'

export interface RcMinMaxTrim {
  min: number[]
  max: number[]
  trim: number[]
}

export type CalibKind = 'gyro' | 'level' | 'baro' | 'accel' | 'compass'

export async function calibStart(kind: CalibKind): Promise<void> {
  if (!isTauri()) return
  await invoke('calib_start', { kind })
}

export async function calibAccelPos(pos: number): Promise<void> {
  if (!isTauri()) return
  await invoke('calib_accel_pos', { pos })
}

export async function calibCancelAccel(): Promise<void> {
  if (!isTauri()) return
  await invoke('calib_cancel_accel')
}

export async function calibAcceptCompass(): Promise<void> {
  if (!isTauri()) return
  await invoke('calib_accept_compass')
}

export async function calibCancelCompass(): Promise<void> {
  if (!isTauri()) return
  await invoke('calib_cancel_compass')
}

export async function calibSetRcStream(enable: boolean): Promise<void> {
  if (!isTauri()) return
  await invoke('calib_set_rc_stream', { enable })
}

export async function calibStartRc(): Promise<void> {
  if (!isTauri()) return
  await invoke('calib_start_rc')
}

export async function calibSaveRcTrim(): Promise<RcMinMaxTrim | null> {
  if (!isTauri()) return null
  return invoke<RcMinMaxTrim>('calib_save_rc_trim')
}

export async function calibStopRc(): Promise<RcMinMaxTrim | null> {
  if (!isTauri()) return null
  return invoke<RcMinMaxTrim>('calib_stop_rc')
}

export async function cmdMotorTest(
  motor: number,
  throttlePct: number,
  durationS: number,
): Promise<void> {
  if (!isTauri()) return
  await invoke('cmd_motor_test', { motor, throttlePct, durationS })
}
