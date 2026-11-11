import { Channel, invoke } from '@tauri-apps/api/core'
import { isTauri } from '@/lib/tauri'

/*
 * Mirrors src-tauri/src/bridge.rs. Hand-written until ts-rs/specta generation is set up;
 * keep both sides in sync. Every value comes from a real vehicle message — `null` means
 * "no message received yet", never a default.
 */

export interface Telemetry {
  systemId: number | null
  armed: boolean | null
  customMode: number | null
  modeName: string | null
  /** Signature state of the last vehicle HEARTBEAT. */
  heartbeatSignature: 'none' | 'verified' | 'unverified' | null
  rollDeg: number | null
  pitchDeg: number | null
  yawDeg: number | null
  lat: number | null
  lon: number | null
  altRelM: number | null
  headingDeg: number | null
  groundspeedMs: number | null
  climbMs: number | null
  /** e.g. "NO_FIX", "3D_FIX", "RTK_FIXED" */
  gpsFix: string | null
  satellites: number | null
  hdop: number | null
  batteryVoltageV: number | null
  batteryCurrentA: number | null
  batteryRemainingPct: number | null
  homeLat: number | null
  homeLon: number | null
  homeAltM: number | null
  /** Worst EKF_STATUS_REPORT variance (velocity, position, compass, terrain). */
  ekfVarianceMax?: number | null
  /** Raw EKF_STATUS_REPORT flags. */
  ekfFlags?: number | null
}

export interface LinkStats {
  rxPackets: number
  txPackets: number
  lostPackets: number
  lossPercent: number
  rxBytesPerSec: number
  rejectedUnsigned: number
  rejectedBadSignature: number
  rejectedMavlink1: number
}

export type RejectReason = 'unsigned' | 'badSignature' | 'mavlink1'

export type SecurityKind =
  | 'foreignGcs'
  | 'foreignCommand'
  | 'modeChanged'
  | 'linkDegraded'
  | 'linkRecovered'
  | 'radioInterference'

export type RadioReason = 'lowMargin' | 'rssiDrop'

export interface SecurityEventData {
  kind: SecurityKind
  systemId?: number
  componentId?: number
  messageId?: number
  command?: number
  count?: number
  from?: number
  to?: number
  fromName?: string
  toName?: string
  expected?: boolean
  lossPercent?: number
  rssi?: number
  remrssi?: number
  noise?: number
  remnoise?: number
  radioReason?: RadioReason
}

export type UiEvent =
  | { type: 'linkOpened'; link: string; signing: boolean; keyFingerprint: string | null }
  | { type: 'linkClosed'; reason: string | null }
  | { type: 'vehicleConnected'; systemId: number; vehicleType: string; autopilot: string }
  | { type: 'vehicleLost'; systemId: number; silentForS: number }
  | ({ type: 'telemetry' } & Telemetry)
  | ({ type: 'stats' } & LinkStats)
  | {
      type: 'securityAlert'
      systemId: number
      componentId: number
      reason: RejectReason
      count: number
      messageId: number
    }
  | ({ type: 'security' } & SecurityEventData)
  | { type: 'statusText'; severity: number; text: string }
  | { type: 'paramProgress'; received: number; total: number }
  | { type: 'paramPullComplete'; total: number }
  | { type: 'paramPullIncomplete'; missing: number[] }
  | {
      type: 'paramChanged'
      name: string
      old: number | null
      new: number
      source: 'ours' | 'external'
      isProtected: boolean
    }
  | { type: 'externalParamChange'; name: string; isProtected: boolean }
  | {
      type: 'missionProgress'
      missionType: number
      isUpload: boolean
      done: number
      total: number
    }
  | { type: 'missionCurrent'; seq: number }
  | { type: 'missionItemReached'; seq: number }
  | { type: 'calibAccelPosRequested'; pos: number; posName: string; posNameTr: string }
  | { type: 'calibAccelComplete'; success: boolean; message: string }
  | { type: 'calibCompassProgress'; compassId: number; pct: number; status: number }
  | {
      type: 'calibCompassReport'
      compassId: number
      fitness: number
      status: number
      autosaved: boolean
    }
  | { type: 'calibCompassComplete'; success: boolean; rebootRequired: boolean }
  | { type: 'calibRcChannels'; channels: number[]; rssi: number }
  | { type: 'calibRcProgress'; min: number[]; max: number[]; trim: number[] }
  | { type: 'calibSimpleComplete'; kind: string; success: boolean; message: string }

export interface UiError {
  code: string
  messageTr: string
  detail: string
}

export interface KeyInfo {
  name: string
  fingerprint: string
}

export type PortKind = 'autopilot' | 'radio' | 'bluetooth' | 'other'

export interface PortInfo {
  name: string
  autopilot: string | null
  product: string | null
  kind?: PortKind
  label?: string
}

export function formatPortLabel(port: PortInfo): string {
  if (port.label) return port.label
  if (port.kind === 'autopilot' || port.autopilot) {
    return `${port.name} — ${port.autopilot ?? 'Otopilot'} (USB)`
  }
  if (port.kind === 'radio') {
    return `${port.name} — Telemetri radyosu (USB-seri)`
  }
  if (port.kind === 'bluetooth') {
    return `${port.name} — Bluetooth`
  }
  return `${port.name} — ${port.product || 'Seri port'}`
}

export function isUiError(e: unknown): e is UiError {
  return typeof e === 'object' && e !== null && 'code' in e && 'messageTr' in e
}

export async function connectLink(
  link: string,
  keyName: string | null,
  onEvent: (e: UiEvent) => void,
): Promise<void> {
  const channel = new Channel<UiEvent>()
  channel.onmessage = onEvent
  await invoke('connect', { link, keyName, onEvent: channel })
}

export async function disconnectLink(): Promise<void> {
  if (!isTauri()) return
  await invoke('disconnect')
}

export async function listSigningKeys(): Promise<KeyInfo[]> {
  if (!isTauri()) return []
  return invoke<KeyInfo[]>('list_signing_keys')
}

export async function createSigningKey(
  name: string,
  passphrase?: string | null,
): Promise<KeyInfo> {
  if (!isTauri()) throw new Error('İmza anahtarı sadece masaüstü uygulamasında oluşturulabilir')
  return invoke<KeyInfo>('create_signing_key', { name, passphrase: passphrase || null })
}

export async function deleteSigningKey(name: string): Promise<void> {
  if (!isTauri()) return
  await invoke('delete_signing_key', { name })
}

export async function listSerialPorts(): Promise<PortInfo[]> {
  if (!isTauri()) return []
  return invoke<PortInfo[]>('list_serial_ports')
}
