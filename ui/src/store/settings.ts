import { create } from 'zustand'

export type AltUnit = 'm' | 'ft'
export type SpeedUnit = 'm/s' | 'km/h'
export type MapLayer = 'satellite' | 'street' | 'hybrid' | 'dark'

export interface ConnectionProfile {
  id: string
  name: string
  address: string
  keyName?: string | null
}

export const DEFAULT_PROFILES: ConnectionProfile[] = [
  { id: 'sitl-udp', name: 'SITL (UDP)', address: 'udp:0.0.0.0:14550', keyName: null },
  { id: 'sitl-tcp', name: 'SITL (TCP)', address: 'tcp:127.0.0.1:5762', keyName: null },
]

interface SettingsState {
  // Units
  altUnit: AltUnit
  speedUnit: SpeedUnit
  setAltUnit: (unit: AltUnit) => void
  setSpeedUnit: (unit: SpeedUnit) => void

  // Connection profiles
  profiles: ConnectionProfile[]
  saveProfile: (profile: Omit<ConnectionProfile, 'id'> & { id?: string }) => void
  deleteProfile: (id: string) => void

  // Map defaults
  defaultLayer: MapLayer
  followVehicleDefault: boolean
  setDefaultLayer: (layer: MapLayer) => void
  setFollowVehicleDefault: (follow: boolean) => void
}

const STORAGE_KEY = 'lunaruav_settings_v1'

interface PersistedSettings {
  altUnit?: AltUnit
  speedUnit?: SpeedUnit
  profiles?: ConnectionProfile[]
  defaultLayer?: MapLayer
  followVehicleDefault?: boolean
}

function loadSettings(): PersistedSettings {
  if (typeof window === 'undefined') return {}
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return {}
    return JSON.parse(raw) as PersistedSettings
  } catch {
    return {}
  }
}

function persistSettings(data: PersistedSettings) {
  if (typeof window === 'undefined') return
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(data))
  } catch {
    // ignore
  }
}

const initial = loadSettings()

export const useSettingsStore = create<SettingsState>((set, get) => ({
  altUnit: initial.altUnit ?? 'm',
  speedUnit: initial.speedUnit ?? 'm/s',
  profiles: initial.profiles && initial.profiles.length > 0 ? initial.profiles : DEFAULT_PROFILES,
  defaultLayer: initial.defaultLayer ?? 'satellite',
  followVehicleDefault: initial.followVehicleDefault ?? true,

  setAltUnit: (unit) => {
    set({ altUnit: unit })
    const { altUnit, speedUnit, profiles, defaultLayer, followVehicleDefault } = get()
    persistSettings({ altUnit, speedUnit, profiles, defaultLayer, followVehicleDefault })
  },

  setSpeedUnit: (unit) => {
    set({ speedUnit: unit })
    const { altUnit, speedUnit, profiles, defaultLayer, followVehicleDefault } = get()
    persistSettings({ altUnit, speedUnit, profiles, defaultLayer, followVehicleDefault })
  },

  saveProfile: (p) => {
    const current = get().profiles
    let updated: ConnectionProfile[]
    if (p.id) {
      const id = p.id
      updated = current.map((item) => (item.id === id ? { ...item, ...p, id } : item))
    } else {
      const newProfile: ConnectionProfile = {
        ...p,
        id: `prof-${Date.now()}-${Math.random().toString(36).substring(2, 6)}`,
      }
      updated = [...current, newProfile]
    }
    set({ profiles: updated })
    const { altUnit, speedUnit, defaultLayer, followVehicleDefault } = get()
    persistSettings({ altUnit, speedUnit, profiles: updated, defaultLayer, followVehicleDefault })
  },

  deleteProfile: (id) => {
    const updated = get().profiles.filter((p) => p.id !== id)
    set({ profiles: updated })
    const { altUnit, speedUnit, defaultLayer, followVehicleDefault } = get()
    persistSettings({ altUnit, speedUnit, profiles: updated, defaultLayer, followVehicleDefault })
  },

  setDefaultLayer: (layer) => {
    set({ defaultLayer: layer })
    const { altUnit, speedUnit, profiles, defaultLayer, followVehicleDefault } = get()
    persistSettings({ altUnit, speedUnit, profiles, defaultLayer, followVehicleDefault })
  },

  setFollowVehicleDefault: (follow) => {
    set({ followVehicleDefault: follow })
    const { altUnit, speedUnit, profiles, defaultLayer, followVehicleDefault } = get()
    persistSettings({ altUnit, speedUnit, profiles, defaultLayer, followVehicleDefault })
  },
}))
