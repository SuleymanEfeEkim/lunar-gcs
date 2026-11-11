import { create } from 'zustand'
import {
  calibAcceptCompass,
  calibAccelPos,
  calibCancelAccel,
  calibCancelCompass,
  calibSaveRcTrim,
  calibSetRcStream,
  calibStart,
  calibStartRc,
  calibStopRc,
  cmdMotorTest,
} from '@/lib/calibration'
import { cmdRebootAutopilot } from '@/lib/commands'
import type { UiEvent } from '@/lib/telemetry'

export type SetupStepId =
  | 'firmware'
  | 'frame'
  | 'accel'
  | 'level'
  | 'compass'
  | 'rc'
  | 'flightModes'
  | 'battery'
  | 'failsafe'
  | 'motorTest'
  | 'esc'

export interface SetupStepMeta {
  id: SetupStepId
  titleKey: string
  descKey: string
}

export const SETUP_STEPS: SetupStepMeta[] = [
  { id: 'firmware', titleKey: 'setup.steps.firmware.title', descKey: 'setup.steps.firmware.desc' },
  { id: 'frame', titleKey: 'setup.steps.frame.title', descKey: 'setup.steps.frame.desc' },
  { id: 'accel', titleKey: 'setup.steps.accel.title', descKey: 'setup.steps.accel.desc' },
  { id: 'level', titleKey: 'setup.steps.level.title', descKey: 'setup.steps.level.desc' },
  { id: 'compass', titleKey: 'setup.steps.compass.title', descKey: 'setup.steps.compass.desc' },
  { id: 'rc', titleKey: 'setup.steps.rc.title', descKey: 'setup.steps.rc.desc' },
  { id: 'flightModes', titleKey: 'setup.steps.flightModes.title', descKey: 'setup.steps.flightModes.desc' },
  { id: 'battery', titleKey: 'setup.steps.battery.title', descKey: 'setup.steps.battery.desc' },
  { id: 'failsafe', titleKey: 'setup.steps.failsafe.title', descKey: 'setup.steps.failsafe.desc' },
  { id: 'motorTest', titleKey: 'setup.steps.motorTest.title', descKey: 'setup.steps.motorTest.desc' },
  { id: 'esc', titleKey: 'setup.steps.esc.title', descKey: 'setup.steps.esc.desc' },
]

export interface CompassProgressEntry {
  pct: number
  status: number
}

export interface CompassReportEntry {
  fitness: number
  status: number
  autosaved: boolean
}

export type CalibStatus = 'idle' | 'running' | 'success' | 'failed'

export interface SetupState {
  activeStep: SetupStepId
  completedSteps: Record<SetupStepId, boolean>

  // Accel 6-pos
  accelPos: number | null
  accelPosName: string
  accelPosNameTr: string
  accelStatus: CalibStatus
  accelMessage: string

  // Simple calibrations
  levelStatus: CalibStatus
  levelMessage: string
  gyroStatus: CalibStatus
  gyroMessage: string
  baroStatus: CalibStatus
  baroMessage: string

  // Compass
  compassStatus: 'idle' | 'running' | 'waiting_accept' | 'success' | 'failed'
  compassProgress: Record<number, CompassProgressEntry>
  compassReports: Record<number, CompassReportEntry>
  compassRebootRequired: boolean

  // RC
  rcChannels: number[]
  rcRssi: number
  rcIsCalibrating: boolean
  rcMin: number[]
  rcMax: number[]
  rcTrim: number[]
  rcStreamActive: boolean

  // Motor test
  motorTestMotor: number
  motorTestThrottlePct: number
  motorTestDurationS: number
  motorTestStatus: CalibStatus
  motorTestMessage: string

  // Actions
  setActiveStep: (step: SetupStepId) => void
  nextStep: () => void
  prevStep: () => void
  markStepCompleted: (step: SetupStepId, completed: boolean) => void

  startAccel: () => Promise<void>
  sendAccelPosition: (pos: number) => Promise<void>
  cancelAccel: () => Promise<void>

  startLevel: () => Promise<void>
  startGyro: () => Promise<void>
  startBaro: () => Promise<void>

  startCompass: () => Promise<void>
  acceptCompass: () => Promise<void>
  cancelCompass: () => Promise<void>
  rebootAutopilot: () => Promise<void>

  setRcStreamActive: (enable: boolean) => Promise<void>
  startRcCalibration: () => Promise<void>
  saveRcTrimSticks: () => Promise<void>
  stopRcCalibration: () => Promise<void>

  setMotorTestParams: (motor: number, throttlePct: number, durationS: number) => void
  runMotorTest: (motor: number, throttlePct: number, durationS: number) => Promise<void>

  handleCalibrationEvent: (e: UiEvent) => void
  reset: () => void
}

export function computeActiveSlot(pwm: number | null | undefined): number | null {
  if (pwm == null || pwm <= 0) return null
  if (pwm < 1231) return 1
  if (pwm < 1361) return 2
  if (pwm < 1491) return 3
  if (pwm < 1621) return 4
  if (pwm < 1750) return 5
  return 6
}

const initialCompleted: Record<SetupStepId, boolean> = {
  firmware: false,
  frame: false,
  accel: false,
  level: false,
  compass: false,
  rc: false,
  flightModes: false,
  battery: false,
  failsafe: false,
  motorTest: false,
  esc: false,
}

export const useSetupStore = create<SetupState>((set, get) => ({
  activeStep: 'firmware',
  completedSteps: { ...initialCompleted },

  accelPos: null,
  accelPosName: '',
  accelPosNameTr: '',
  accelStatus: 'idle',
  accelMessage: '',

  levelStatus: 'idle',
  levelMessage: '',
  gyroStatus: 'idle',
  gyroMessage: '',
  baroStatus: 'idle',
  baroMessage: '',

  compassStatus: 'idle',
  compassProgress: {},
  compassReports: {},
  compassRebootRequired: false,

  rcChannels: Array(16).fill(1500),
  rcRssi: 0,
  rcIsCalibrating: false,
  rcMin: Array(16).fill(1500),
  rcMax: Array(16).fill(1500),
  rcTrim: Array(16).fill(1500),
  rcStreamActive: false,

  motorTestMotor: 1,
  motorTestThrottlePct: 10,
  motorTestDurationS: 2,
  motorTestStatus: 'idle',
  motorTestMessage: '',

  setActiveStep: (step) => {
    const prev = get().activeStep
    if (prev === 'rc' && step !== 'rc' && get().rcStreamActive) {
      void get().setRcStreamActive(false)
    } else if (step === 'rc' && !get().rcStreamActive) {
      void get().setRcStreamActive(true)
    }
    set({ activeStep: step })
  },

  nextStep: () => {
    const currentIdx = SETUP_STEPS.findIndex((s) => s.id === get().activeStep)
    if (currentIdx >= 0 && currentIdx < SETUP_STEPS.length - 1) {
      get().setActiveStep(SETUP_STEPS[currentIdx + 1].id)
    }
  },

  prevStep: () => {
    const currentIdx = SETUP_STEPS.findIndex((s) => s.id === get().activeStep)
    if (currentIdx > 0) {
      get().setActiveStep(SETUP_STEPS[currentIdx - 1].id)
    }
  },

  markStepCompleted: (step, completed) => {
    set((state) => ({
      completedSteps: { ...state.completedSteps, [step]: completed },
    }))
  },

  startAccel: async () => {
    set({
      accelStatus: 'running',
      accelMessage: '',
      accelPos: null,
      accelPosName: '',
      accelPosNameTr: '',
    })
    try {
      await calibStart('accel')
    } catch (e) {
      set({
        accelStatus: 'failed',
        accelMessage: e instanceof Error ? e.message : String(e),
      })
    }
  },

  sendAccelPosition: async (pos) => {
    try {
      await calibAccelPos(pos)
    } catch (e) {
      set({
        accelStatus: 'failed',
        accelMessage: e instanceof Error ? e.message : String(e),
      })
    }
  },

  cancelAccel: async () => {
    try {
      await calibCancelAccel()
      set({ accelStatus: 'idle', accelPos: null, accelMessage: 'İptal edildi' })
    } catch (e) {
      set({ accelMessage: e instanceof Error ? e.message : String(e) })
    }
  },

  startLevel: async () => {
    set({ levelStatus: 'running', levelMessage: '' })
    try {
      await calibStart('level')
      set({
        levelStatus: 'success',
        levelMessage: 'Level kalibrasyonu başarılı',
        completedSteps: { ...get().completedSteps, level: true },
      })
    } catch (e) {
      set({
        levelStatus: 'failed',
        levelMessage: e instanceof Error ? e.message : String(e),
      })
    }
  },

  startGyro: async () => {
    set({ gyroStatus: 'running', gyroMessage: '' })
    try {
      await calibStart('gyro')
      set({ gyroStatus: 'success', gyroMessage: 'Gyro kalibrasyonu başarılı' })
    } catch (e) {
      set({
        gyroStatus: 'failed',
        gyroMessage: e instanceof Error ? e.message : String(e),
      })
    }
  },

  startBaro: async () => {
    set({ baroStatus: 'running', baroMessage: '' })
    try {
      await calibStart('baro')
      set({ baroStatus: 'success', baroMessage: 'Barometre kalibrasyonu başarılı' })
    } catch (e) {
      set({
        baroStatus: 'failed',
        baroMessage: e instanceof Error ? e.message : String(e),
      })
    }
  },

  startCompass: async () => {
    set({
      compassStatus: 'running',
      compassProgress: {},
      compassReports: {},
      compassRebootRequired: false,
    })
    try {
      await calibStart('compass')
    } catch {
      set({ compassStatus: 'failed' })
    }
  },

  acceptCompass: async () => {
    try {
      await calibAcceptCompass()
      set({
        compassStatus: 'success',
        compassRebootRequired: true,
        completedSteps: { ...get().completedSteps, compass: true },
      })
    } catch {
      set({ compassStatus: 'failed' })
    }
  },

  cancelCompass: async () => {
    try {
      await calibCancelCompass()
      set({ compassStatus: 'idle' })
    } catch {
      // ignore
    }
  },

  rebootAutopilot: async () => {
    try {
      await cmdRebootAutopilot()
      set({ compassRebootRequired: false })
    } catch {
      // ignore
    }
  },

  setRcStreamActive: async (enable) => {
    try {
      await calibSetRcStream(enable)
      set({ rcStreamActive: enable })
    } catch {
      // fallback
    }
  },

  startRcCalibration: async () => {
    try {
      await calibStartRc()
      set({
        rcIsCalibrating: true,
        rcMin: [...get().rcChannels],
        rcMax: [...get().rcChannels],
      })
    } catch {
      // ignore
    }
  },

  saveRcTrimSticks: async () => {
    try {
      const res = await calibSaveRcTrim()
      if (res) {
        set({ rcTrim: res.trim })
      }
    } catch {
      // ignore
    }
  },

  stopRcCalibration: async () => {
    try {
      const res = await calibStopRc()
      if (res) {
        set({
          rcIsCalibrating: false,
          rcMin: res.min,
          rcMax: res.max,
          rcTrim: res.trim,
        })
      } else {
        set({ rcIsCalibrating: false })
      }
    } catch {
      set({ rcIsCalibrating: false })
    }
  },

  setMotorTestParams: (motor, throttlePct, durationS) => {
    set({
      motorTestMotor: motor,
      motorTestThrottlePct: Math.min(20, Math.max(1, throttlePct)),
      motorTestDurationS: Math.min(5, Math.max(1, durationS)),
    })
  },

  runMotorTest: async (motor, throttlePct, durationS) => {
    set({ motorTestStatus: 'running', motorTestMessage: '' })
    try {
      await cmdMotorTest(motor, throttlePct, durationS)
      set({
        motorTestStatus: 'success',
        motorTestMessage: `Motor ${motor} testi başarıyla çalıştırıldı`,
        completedSteps: { ...get().completedSteps, motorTest: true },
      })
    } catch (e) {
      set({
        motorTestStatus: 'failed',
        motorTestMessage: e instanceof Error ? e.message : String(e),
      })
    }
  },

  handleCalibrationEvent: (e) => {
    switch (e.type) {
      case 'calibAccelPosRequested':
        set({
          accelStatus: 'running',
          accelPos: e.pos,
          accelPosName: e.posName,
          accelPosNameTr: e.posNameTr,
        })
        break

      case 'calibAccelComplete':
        set((state) => ({
          accelStatus: e.success ? 'success' : 'failed',
          accelMessage: e.message,
          accelPos: null,
          completedSteps: { ...state.completedSteps, accel: e.success },
        }))
        break

      case 'calibCompassProgress':
        set((state) => ({
          compassStatus: state.compassStatus === 'idle' ? 'running' : state.compassStatus,
          compassProgress: {
            ...state.compassProgress,
            [e.compassId]: { pct: e.pct, status: e.status },
          },
        }))
        break

      case 'calibCompassReport':
        set((state) => {
          const updatedReports = {
            ...state.compassReports,
            [e.compassId]: {
              fitness: e.fitness,
              status: e.status,
              autosaved: e.autosaved,
            },
          }
          const nextStatus = e.autosaved
            ? 'success'
            : state.compassStatus === 'running'
              ? 'waiting_accept'
              : state.compassStatus
          return {
            compassReports: updatedReports,
            compassStatus: nextStatus,
          }
        })
        break

      case 'calibCompassComplete':
        set((state) => ({
          compassStatus: e.success ? 'success' : 'failed',
          compassRebootRequired: e.rebootRequired,
          completedSteps: { ...state.completedSteps, compass: e.success },
        }))
        break

      case 'calibRcChannels':
        set((state) => {
          const channels = [...e.channels]
          // If calibrating, update min/max dynamically in UI
          let min = state.rcMin
          let max = state.rcMax
          if (state.rcIsCalibrating) {
            min = state.rcMin.map((m, i) =>
              channels[i] > 0 ? Math.min(m, channels[i]) : m,
            )
            max = state.rcMax.map((m, i) =>
              channels[i] > 0 ? Math.max(m, channels[i]) : m,
            )
          }
          return {
            rcChannels: channels,
            rcRssi: e.rssi,
            rcMin: min,
            rcMax: max,
          }
        })
        break

      case 'calibRcProgress':
        set({
          rcMin: e.min,
          rcMax: e.max,
          rcTrim: e.trim,
        })
        break

      case 'calibSimpleComplete':
        if (e.kind === 'level') {
          set((state) => ({
            levelStatus: e.success ? 'success' : 'failed',
            levelMessage: e.message,
            completedSteps: { ...state.completedSteps, level: e.success },
          }))
        } else if (e.kind === 'gyro') {
          set({
            gyroStatus: e.success ? 'success' : 'failed',
            gyroMessage: e.message,
          })
        } else if (e.kind === 'baro') {
          set({
            baroStatus: e.success ? 'success' : 'failed',
            baroMessage: e.message,
          })
        } else if (e.kind.startsWith('motor_')) {
          set((state) => ({
            motorTestStatus: e.success ? 'success' : 'failed',
            motorTestMessage: e.message,
            completedSteps: { ...state.completedSteps, motorTest: e.success },
          }))
        }
        break
    }
  },

  reset: () => {
    set({
      activeStep: 'firmware',
      completedSteps: { ...initialCompleted },
      accelPos: null,
      accelPosName: '',
      accelPosNameTr: '',
      accelStatus: 'idle',
      accelMessage: '',
      levelStatus: 'idle',
      levelMessage: '',
      gyroStatus: 'idle',
      gyroMessage: '',
      baroStatus: 'idle',
      baroMessage: '',
      compassStatus: 'idle',
      compassProgress: {},
      compassReports: {},
      compassRebootRequired: false,
      rcIsCalibrating: false,
      rcStreamActive: false,
      motorTestStatus: 'idle',
      motorTestMessage: '',
    })
  },
}))
