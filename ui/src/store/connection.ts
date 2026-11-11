import { create } from 'zustand'
import {
  connectLink,
  disconnectLink,
  isUiError,
  type LinkStats,
  type RadioReason,
  type RejectReason,
  type SecurityKind,
  type Telemetry,
  type UiError,
  type UiEvent,
} from '@/lib/telemetry'
import { setAllowBlockedArm as apiSetAllowBlockedArm } from '@/lib/commands'
import { isTauri } from '@/lib/tauri'
import { useMissionStore } from '@/store/mission'
import { useParamsStore } from '@/store/params'
import { useSetupStore } from '@/store/setup'

/**
 * Link lifecycle as the UI shows it:
 * - idle: no link open
 * - connecting: opening the transport
 * - waiting: link open, no vehicle HEARTBEAT yet
 * - connected: vehicle heartbeats arriving
 * - lost: vehicle stopped sending heartbeats (link still open)
 */
export type LinkStatus = 'idle' | 'connecting' | 'waiting' | 'connected' | 'lost'

export type AlertSeverity = 'danger' | 'warn' | 'info' | 'ok'

export interface BaseAlertEntry {
  id: number
  at: number
  severity?: AlertSeverity
  repeatCount?: number
}

export function getAlertKey(alert: SecurityAlertEntry): string {
  if (alert.kind === undefined) {
    return `reject:${alert.systemId}:${alert.componentId}:${alert.reason}:${alert.messageId}`
  }
  return `sec:${alert.kind}:${alert.systemId ?? ''}:${alert.componentId ?? ''}:${alert.messageId ?? ''}:${alert.command ?? ''}:${alert.radioReason ?? ''}:${alert.from ?? ''}:${alert.to ?? ''}`
}

export interface SigningRejectAlertEntry extends BaseAlertEntry {
  kind?: undefined
  systemId: number
  componentId: number
  reason: RejectReason
  count: number
  messageId: number
}

/** Health alerts raised by the UI from real telemetry crossing DESIGN.md §5 thresholds. */
export type HealthKind = 'batteryCritical' | 'linkCritical' | 'gpsCritical' | 'ekfCritical'

export interface SecurityMonitorAlertEntry extends BaseAlertEntry {
  kind: SecurityKind | HealthKind
  /** Turkish text for health alerts. */
  text?: string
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

export type SecurityAlertEntry = SigningRejectAlertEntry | SecurityMonitorAlertEntry

export interface StatusTextEntry {
  id: number
  at: number
  severity: number
  text: string
  /** 'vehicle' = STATUSTEXT from the autopilot; 'gcs' = our own command / expected event. */
  source?: 'vehicle' | 'gcs'
}

export interface VehicleInfo {
  systemId: number
  vehicleType: string
  autopilot: string
}

interface ConnectionState {
  status: LinkStatus
  link: string | null
  signing: boolean
  keyFingerprint: string | null
  vehicle: VehicleInfo | null
  telemetry: Telemetry | null
  /** Date.now() of the last telemetry snapshot (staleness check, DESIGN.md §5). */
  telemetryAt: number | null
  stats: LinkStats | null
  alerts: SecurityAlertEntry[]
  statusTexts: StatusTextEntry[]
  error: UiError | null
  lostSilentForS: number | null
  lostAt: number | null
  homeLat: number | null
  homeLon: number | null
  homeAltM: number | null
  allowBlockedArm: boolean
  lastLink: string | null
  lastKeyName: string | null
  connect: (link: string, keyName: string | null) => Promise<void>
  reconnect: () => Promise<void>
  disconnect: () => Promise<void>
  clearAlerts: () => void
  /** Raise or refresh a UI health alert (critical battery, link, GPS, EKF). */
  raiseHealthAlert: (kind: HealthKind, text: string) => void
  /** Add an entry to the event log (our own commands and expected events). */
  logEvent: (text: string, severity?: number) => void
  setAllowBlockedArm: (allow: boolean) => Promise<void>
}

const MAX_ALERTS = 50
const MAX_STATUS_TEXTS = 100
let nextId = 1

const initialLinkState = {
  status: 'idle' as LinkStatus,
  link: null,
  signing: false,
  keyFingerprint: null,
  vehicle: null,
  telemetry: null,
  telemetryAt: null,
  stats: null,
  lostSilentForS: null,
  lostAt: null,
  homeLat: null,
  homeLon: null,
  homeAltM: null,
}

/// Dev/SITL arm override, persisted so an app restart does not silently re-block arming.
const ALLOW_BLOCKED_ARM_KEY = 'lunaruav.dev.allowBlockedArm'
function loadAllowBlockedArm(): boolean {
  try {
    return localStorage.getItem(ALLOW_BLOCKED_ARM_KEY) === '1'
  } catch {
    return false
  }
}

const LAST_LINK_KEY = 'lunaruav.connection.lastLink'
const LAST_KEY_NAME_KEY = 'lunaruav.connection.lastKeyName'

function loadLastConnection(): { lastLink: string | null; lastKeyName: string | null } {
  try {
    return {
      lastLink: localStorage.getItem(LAST_LINK_KEY),
      lastKeyName: localStorage.getItem(LAST_KEY_NAME_KEY),
    }
  } catch {
    return { lastLink: null, lastKeyName: null }
  }
}

export const useConnection = create<ConnectionState>((set, get) => {
  const savedConn = loadLastConnection()

  const onEvent = (e: UiEvent): void => {
    switch (e.type) {
      case 'linkOpened':
        set({
          status: 'waiting',
          link: e.link,
          signing: e.signing,
          keyFingerprint: e.keyFingerprint,
          lastLink: e.link,
        })
        try {
          if (e.link) localStorage.setItem(LAST_LINK_KEY, e.link)
        } catch {
          // ignore
        }
        break
      case 'linkClosed':
        set({ ...initialLinkState })
        useMissionStore.setState({
          onVehicle: null,
          isReadingVehicle: false,
          vehicleMissionError: null,
        })
        break
      case 'vehicleConnected':
        useSetupStore.setState({ compassRebootRequired: false })
        set({
          status: 'connected',
          vehicle: { systemId: e.systemId, vehicleType: e.vehicleType, autopilot: e.autopilot },
          lostSilentForS: null,
          lostAt: null,
        })
        void useMissionStore.getState().readVehicleMission()
        break
      case 'vehicleLost':
        set({
          status: 'lost',
          lostSilentForS: Math.round(e.silentForS),
          lostAt: Date.now(),
        })
        break
      case 'telemetry': {
        const { type: _type, ...telemetry } = e
        const nextHomeLat = telemetry.homeLat ?? get().homeLat
        const nextHomeLon = telemetry.homeLon ?? get().homeLon
        const nextHomeAltM = telemetry.homeAltM ?? get().homeAltM
        set({
          telemetry,
          telemetryAt: Date.now(),
          homeLat: nextHomeLat,
          homeLon: nextHomeLon,
          homeAltM: nextHomeAltM,
        })
        if (nextHomeLat != null && nextHomeLon != null) {
          useMissionStore.getState().setHomePosition([nextHomeLat, nextHomeLon, nextHomeAltM ?? 0])
        }
        break
      }
      case 'stats': {
        const { type: _type, ...stats } = e
        set({ stats })
        break
      }
      case 'securityAlert': {
        const { type: _type, ...alert } = e
        const newEntry: SecurityAlertEntry = {
          id: nextId++,
          at: Date.now(),
          severity: 'danger' as AlertSeverity,
          repeatCount: 1,
          ...alert,
        }
        const key = getAlertKey(newEntry)
        const currentAlerts = get().alerts
        const existingIdx = currentAlerts.findIndex((a) => getAlertKey(a) === key)
        if (existingIdx >= 0) {
          const existing = currentAlerts[existingIdx]
          const updated: SecurityAlertEntry = {
            ...existing,
            at: newEntry.at,
            count: alert.count,
            repeatCount: (existing.repeatCount ?? 1) + 1,
          }
          const nextAlerts = [updated, ...currentAlerts.filter((_, idx) => idx !== existingIdx)]
          set({ alerts: nextAlerts.slice(0, MAX_ALERTS) })
        } else {
          set({
            alerts: [newEntry, ...currentAlerts].slice(0, MAX_ALERTS),
          })
        }
        break
      }
      case 'security': {
        const { type: _type, ...data } = e
        // Our own (expected) mode change and a recovered link are events, not threats (DESIGN.md §7).
        if ((data.kind === 'modeChanged' && data.expected) || data.kind === 'linkRecovered') {
          const text =
            data.kind === 'modeChanged'
              ? `Mod değişti: ${data.fromName ?? data.from ?? '?'} → ${data.toName ?? data.to ?? '?'} (GCS isteği)`
              : 'Link normale döndü'
          get().logEvent(text, 6)
          break
        }
        let severity: AlertSeverity = 'danger'
        if (data.kind === 'modeChanged') {
          // Only unexpected changes reach here (expected ones went to the event log).
          severity = 'danger'
        }
        const newEntry: SecurityAlertEntry = {
          id: nextId++,
          at: Date.now(),
          severity,
          repeatCount: 1,
          ...data,
        }
        const key = getAlertKey(newEntry)
        const currentAlerts = get().alerts
        const existingIdx = currentAlerts.findIndex((a) => getAlertKey(a) === key)
        if (existingIdx >= 0) {
          const existing = currentAlerts[existingIdx]
          const updated: SecurityAlertEntry = {
            ...existing,
            ...data,
            at: newEntry.at,
            severity,
            repeatCount: (existing.repeatCount ?? 1) + 1,
          }
          const nextAlerts = [updated, ...currentAlerts.filter((_, idx) => idx !== existingIdx)]
          set({ alerts: nextAlerts.slice(0, MAX_ALERTS) })
        } else {
          set({
            alerts: [newEntry, ...currentAlerts].slice(0, MAX_ALERTS),
          })
        }
        break
      }
      case 'statusText': {
        const lower = e.text.toLowerCase()
        if (lower.includes('reboot')) {
          useSetupStore.setState({ compassRebootRequired: true })
        }
        set({
          statusTexts: [
            { id: nextId++, at: Date.now(), severity: e.severity, text: e.text, source: 'vehicle' as const },
            ...get().statusTexts,
          ].slice(0, MAX_STATUS_TEXTS),
        })
        break
      }
      case 'paramProgress':
      case 'paramPullComplete':
      case 'paramPullIncomplete':
      case 'paramChanged':
      case 'externalParamChange':
        useParamsStore.getState().handleParamEvent(e)
        break
      case 'missionProgress':
      case 'missionCurrent':
      case 'missionItemReached':
        useMissionStore.getState().handleMissionEvent(e)
        break
      case 'calibAccelPosRequested':
      case 'calibAccelComplete':
      case 'calibCompassProgress':
      case 'calibCompassReport':
      case 'calibCompassComplete':
      case 'calibRcChannels':
      case 'calibRcProgress':
      case 'calibSimpleComplete':
        useSetupStore.getState().handleCalibrationEvent(e)
        break
    }
  }

  return {
    ...initialLinkState,
    alerts: [],
    statusTexts: [],
    error: null,
    allowBlockedArm: loadAllowBlockedArm(),

    raiseHealthAlert: (kind, text) => {
      const now = Date.now()
      const current = get().alerts
      const idx = current.findIndex((a) => a.kind === kind)
      if (idx >= 0) {
        const existing = current[idx]
        const updated = {
          ...existing,
          text,
          at: now,
          repeatCount: (existing.repeatCount ?? 1) + 1,
        } as SecurityAlertEntry
        set({ alerts: [updated, ...current.filter((_, i) => i !== idx)].slice(0, MAX_ALERTS) })
      } else {
        const entry: SecurityAlertEntry = {
          id: nextId++,
          at: now,
          severity: 'danger',
          repeatCount: 1,
          kind,
          text,
        }
        set({ alerts: [entry, ...current].slice(0, MAX_ALERTS) })
      }
    },

    logEvent: (text, severity = 6) => {
      set({
        statusTexts: [
          { id: nextId++, at: Date.now(), severity, text, source: 'gcs' as const },
          ...get().statusTexts,
        ].slice(0, MAX_STATUS_TEXTS),
      })
    },
    lastLink: savedConn.lastLink,
    lastKeyName: savedConn.lastKeyName,

    connect: async (link, keyName) => {
      if (!isTauri()) {
        set({
          error: {
            code: 'no-desktop',
            messageTr: 'Bağlantı yalnızca masaüstü uygulamasında çalışır',
            detail: 'not running inside Tauri',
          },
        })
        return
      }
      set({ ...initialLinkState, status: 'connecting', error: null, alerts: [], statusTexts: [] })
      try {
        // The bridge keeps the dev override in memory only: push the persisted value first
        // so it applies to this connection even after an app restart.
        await apiSetAllowBlockedArm(get().allowBlockedArm).catch(() => undefined)
        await connectLink(link, keyName, onEvent)
        set({ lastLink: link, lastKeyName: keyName })
        try {
          if (link) localStorage.setItem(LAST_LINK_KEY, link)
          if (keyName) localStorage.setItem(LAST_KEY_NAME_KEY, keyName)
          else localStorage.removeItem(LAST_KEY_NAME_KEY)
        } catch {
          // ignore
        }
      } catch (err) {
        set({
          ...initialLinkState,
          error: isUiError(err)
            ? err
            : { code: 'unknown', messageTr: 'Bağlantı açılamadı', detail: String(err) },
        })
      }
    },

    reconnect: async () => {
      const { lastLink, lastKeyName, connect } = get()
      if (lastLink) {
        await connect(lastLink, lastKeyName)
      }
    },

    disconnect: async () => {
      await disconnectLink()
      set({ ...initialLinkState })
      useMissionStore.setState({
        onVehicle: null,
        isReadingVehicle: false,
        vehicleMissionError: null,
      })
    },

    clearAlerts: () => set({ alerts: [] }),

    setAllowBlockedArm: async (allow: boolean) => {
      set({ allowBlockedArm: allow })
      try {
        localStorage.setItem(ALLOW_BLOCKED_ARM_KEY, allow ? '1' : '0')
      } catch {
        // storage unavailable: still applies for this session
      }
      await apiSetAllowBlockedArm(allow)
    },
  }
})

// Dev-only handle for design screenshots / debugging in the browser preview (not in builds).
if (import.meta.env.DEV && typeof window !== 'undefined') {
  ;(window as unknown as { __lunarConn?: typeof useConnection }).__lunarConn = useConnection
}
