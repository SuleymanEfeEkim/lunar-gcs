import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { SetupPage } from './SetupPage'
import { useSetupStore } from '@/store/setup'
import { useParamsStore } from '@/store/params'
import { useConnection } from '@/store/connection'
import type { UiParam } from '@/lib/params'
import i18n from '@/i18n'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}))

import { invoke } from '@tauri-apps/api/core'

const initialMockParams: UiParam[] = [
  {
    name: 'FRAME_CLASS',
    value: 1,
    rawF32: 1,
    paramType: 2,
    index: 0,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'FRAME_TYPE',
    value: 1,
    rawF32: 1,
    paramType: 2,
    index: 1,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'FLTMODE_CH',
    value: 5,
    rawF32: 5,
    paramType: 2,
    index: 2,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'FLTMODE1',
    value: 0,
    rawF32: 0,
    paramType: 2,
    index: 3,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'FLTMODE2',
    value: 2,
    rawF32: 2,
    paramType: 2,
    index: 4,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'FLTMODE3',
    value: 5,
    rawF32: 5,
    paramType: 2,
    index: 5,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'FLTMODE4',
    value: 3,
    rawF32: 3,
    paramType: 2,
    index: 6,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'FLTMODE5',
    value: 6,
    rawF32: 6,
    paramType: 2,
    index: 7,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'FLTMODE6',
    value: 9,
    rawF32: 9,
    paramType: 2,
    index: 8,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'BATT_MONITOR',
    value: 4,
    rawF32: 4,
    paramType: 2,
    index: 9,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'BATT_CAPACITY',
    value: 5000,
    rawF32: 5000,
    paramType: 9,
    index: 10,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'BATT_VOLT_MULT',
    value: 10.1,
    rawF32: 10.1,
    paramType: 9,
    index: 11,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'BATT_AMP_PERVLT',
    value: 18.0,
    rawF32: 18.0,
    paramType: 9,
    index: 12,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'FS_THR_ENABLE',
    value: 1,
    rawF32: 1,
    paramType: 2,
    index: 13,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'FS_THR_VALUE',
    value: 975,
    rawF32: 975,
    paramType: 2,
    index: 14,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'FS_GCS_ENABLE',
    value: 1,
    rawF32: 1,
    paramType: 2,
    index: 15,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'BATT_FS_LOW_ACT',
    value: 1,
    rawF32: 1,
    paramType: 2,
    index: 16,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'BATT_LOW_VOLT',
    value: 14.0,
    rawF32: 14.0,
    paramType: 9,
    index: 17,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'BATT_FS_CRT_ACT',
    value: 2,
    rawF32: 2,
    paramType: 2,
    index: 18,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'BATT_CRT_VOLT',
    value: 13.2,
    rawF32: 13.2,
    paramType: 9,
    index: 19,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'FENCE_ENABLE',
    value: 1,
    rawF32: 1,
    paramType: 2,
    index: 20,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'FENCE_ACTION',
    value: 1,
    rawF32: 1,
    paramType: 2,
    index: 21,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'FENCE_ALT_MAX',
    value: 120,
    rawF32: 120,
    paramType: 9,
    index: 22,
    isProtected: true,
    metadata: null,
  },
  {
    name: 'RCMAP_ROLL',
    value: 1,
    rawF32: 1,
    paramType: 2,
    index: 23,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'RCMAP_PITCH',
    value: 2,
    rawF32: 2,
    paramType: 2,
    index: 24,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'RCMAP_THROTTLE',
    value: 3,
    rawF32: 3,
    paramType: 2,
    index: 25,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'RCMAP_YAW',
    value: 4,
    rawF32: 4,
    paramType: 2,
    index: 26,
    isProtected: false,
    metadata: null,
  },
  {
    name: 'ESC_CALIBRATION',
    value: 0,
    rawF32: 0,
    paramType: 2,
    index: 27,
    isProtected: true,
    metadata: null,
  },
]

describe('SetupPage and Calibration Wizard', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    vi.clearAllMocks()
    ;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {}

    vi.mocked(invoke).mockImplementation(async (cmd: string, args: unknown) => {
      if (cmd === 'params_set') {
        const payload = args as { name: string; value: number }
        return {
          name: payload.name,
          value: payload.value,
          rawF32: payload.value,
          paramType: 2,
          index: 0,
          isProtected: false,
          metadata: null,
        }
      }
      if (cmd === 'params_failsafe_issues') return []
      if (cmd === 'calib_save_rc_trim' || cmd === 'calib_stop_rc') {
        return { min: Array(16).fill(1000), max: Array(16).fill(2000), trim: Array(16).fill(1500) }
      }
      return undefined
    })

    useSetupStore.getState().reset()
    useParamsStore.getState().reset()
    useParamsStore.setState({
      params: [...initialMockParams],
      pullStatus: { status: 'complete', total: initialMockParams.length },
    })
    useConnection.setState({
      status: 'connected',
      vehicle: { systemId: 1, vehicleType: 'QUADROTOR', autopilot: 'ARDUPILOT' },
      telemetry: {
        armed: false,
        customMode: 0,
        modeName: 'STABILIZE',
        systemId: 1,
        heartbeatSignature: 'none',
        rollDeg: 0,
        pitchDeg: 0,
        yawDeg: 0,
        lat: null,
        lon: null,
        altRelM: 0,
        headingDeg: 0,
        groundspeedMs: 0,
        climbMs: 0,
        gpsFix: '3D',
        satellites: 12,
        hdop: 0.8,
        batteryVoltageV: 15.2,
        batteryCurrentA: 2.1,
        batteryRemainingPct: 85,
        homeLat: null,
        homeLon: null,
        homeAltM: null,
      },
    })
  })

  afterEach(() => {
    useSetupStore.getState().reset()
    useParamsStore.getState().reset()
  })

  it('renders the setup wizard with nav and first step (Firmware)', () => {
    render(<SetupPage />)

    // Heading exists
    expect(screen.getByRole('heading', { level: 1, name: 'Kurulum' })).toBeInTheDocument()

    // Wizard navigation shows step 1 active
    expect(screen.getByRole('heading', { level: 3, name: 'Firmware Yükleme' })).toBeInTheDocument()

    // Step indicator
    expect(screen.getByText('Adım 1 / 11')).toBeInTheDocument()

    // Previous button should be disabled on first step
    const prevBtn = screen.getByRole('button', { name: 'Geri' })
    expect(prevBtn).toBeDisabled()

    // Next button should be enabled
    const nextBtn = screen.getByRole('button', { name: 'İleri' })
    expect(nextBtn).toBeEnabled()
  })

  it('navigates through steps using Next and Back buttons', () => {
    render(<SetupPage />)

    const nextBtn = screen.getByRole('button', { name: 'İleri' })
    const prevBtn = screen.getByRole('button', { name: 'Geri' })

    // Click Next -> Step 2 (Frame)
    fireEvent.click(nextBtn)
    expect(useSetupStore.getState().activeStep).toBe('frame')
    expect(screen.getByText('Adım 2 / 11')).toBeInTheDocument()
    expect(screen.getByRole('heading', { level: 3, name: 'Çerçeve Tipi' })).toBeInTheDocument()

    // Previous button is now enabled
    expect(prevBtn).toBeEnabled()

    // Click Back -> Step 1 (Firmware)
    fireEvent.click(prevBtn)
    expect(useSetupStore.getState().activeStep).toBe('firmware')
    expect(screen.getByText('Adım 1 / 11')).toBeInTheDocument()
  })

  it('FrameStep: allows selecting class/type and saves parameters', async () => {
    useSetupStore.getState().setActiveStep('frame')
    render(<SetupPage />)
    expect(useSetupStore.getState().activeStep).toBe('frame')

    const classSelect = screen.getByLabelText(/Gövde Sınıfı/i)
    fireEvent.change(classSelect, { target: { value: '2' } }) // Hexa

    const saveBtn = screen.getByRole('button', { name: /Çerçeve Ayarlarını Kaydet/i })
    fireEvent.click(saveBtn)

    await act(async () => {
      await Promise.resolve()
    })

    expect(invoke).toHaveBeenCalledWith('params_set', expect.objectContaining({ name: 'FRAME_CLASS' }))
    expect(useSetupStore.getState().completedSteps.frame).toBe(true)
  })

  it('AccelStep: handles 6-position handshake and completion events', async () => {
    useSetupStore.getState().setActiveStep('accel')
    render(<SetupPage />)

    // Initially shows start button
    const startBtn = screen.getByRole('button', { name: /Kalibrasyonu Başlat/i })
    expect(startBtn).toBeInTheDocument()

    fireEvent.click(startBtn)
    expect(invoke).toHaveBeenCalledWith('calib_start', { kind: 'accel' })

    // Simulate event from vehicle requesting position 1 (Level)
    act(() => {
      useSetupStore.getState().handleCalibrationEvent({
        type: 'calibAccelPosRequested',
        pos: 1,
        posName: 'Level',
        posNameTr: 'Düz (Yatay)',
      })
    })

    // "Pozisyon Hazır" button should appear
    const readyBtn = screen.getByRole('button', { name: /Pozisyon Hazır/i })
    expect(readyBtn).toBeInTheDocument()

    // User clicks ready
    fireEvent.click(readyBtn)
    expect(invoke).toHaveBeenCalledWith('calib_accel_pos', { pos: 1 })

    // Simulate completion event
    act(() => {
      useSetupStore.getState().handleCalibrationEvent({
        type: 'calibAccelComplete',
        success: true,
        message: 'Kalibrasyon başarılı',
      })
    })

    expect(useSetupStore.getState().completedSteps.accel).toBe(true)
    expect(screen.getByText(/İvmeölçer Kalibrasyonu Tamamlandı/i)).toBeInTheDocument()
  })

  it('LevelStep: runs level, gyro, and baro calibrations', async () => {
    useSetupStore.getState().setActiveStep('level')
    render(<SetupPage />)

    const levelBtn = screen.getByRole('button', { name: /Level Kalibre Et/i })
    fireEvent.click(levelBtn)
    expect(invoke).toHaveBeenCalledWith('calib_start', { kind: 'level' })

    const gyroBtn = screen.getByRole('button', { name: /Cayro Kalibre Et/i })
    fireEvent.click(gyroBtn)
    expect(invoke).toHaveBeenCalledWith('calib_start', { kind: 'gyro' })

    const baroBtn = screen.getByRole('button', { name: /Barometre Sıfırla/i })
    fireEvent.click(baroBtn)
    expect(invoke).toHaveBeenCalledWith('calib_start', { kind: 'baro' })

    // Simulate level complete event
    act(() => {
      useSetupStore.getState().handleCalibrationEvent({
        type: 'calibSimpleComplete',
        kind: 'level',
        success: true,
        message: 'Level tamamlandı',
      })
    })

    expect(useSetupStore.getState().completedSteps.level).toBe(true)
  })

  it('CompassStep: displays progress and handles report acceptance', async () => {
    useSetupStore.getState().setActiveStep('compass')
    render(<SetupPage />)

    const startBtn = screen.getByRole('button', { name: /Pusula Kalibrasyonunu Başlat/i })
    fireEvent.click(startBtn)
    expect(invoke).toHaveBeenCalledWith('calib_start', { kind: 'compass' })

    // Simulate progress event
    act(() => {
      useSetupStore.getState().handleCalibrationEvent({
        type: 'calibCompassProgress',
        compassId: 0,
        pct: 65,
        status: 2,
      })
    })

    expect(screen.getByText('%65')).toBeInTheDocument()

    // Simulate report event
    act(() => {
      useSetupStore.getState().handleCalibrationEvent({
        type: 'calibCompassReport',
        compassId: 0,
        fitness: 14.2,
        status: 3,
        autosaved: false,
      })
    })

    // Accept button appears
    const acceptBtn = screen.getByRole('button', { name: /Sonuçları Onayla ve Kaydet/i })
    expect(acceptBtn).toBeInTheDocument()
    fireEvent.click(acceptBtn)
    expect(invoke).toHaveBeenCalledWith('calib_accept_compass')

    // Simulate complete event
    act(() => {
      useSetupStore.getState().handleCalibrationEvent({
        type: 'calibCompassComplete',
        success: true,
        rebootRequired: true,
      })
    })

    expect(useSetupStore.getState().completedSteps.compass).toBe(true)
    expect(screen.getByText(/otopilotun yeniden başlatılması gerekir/i)).toBeInTheDocument()
  })

  it('RcStep: shows live PWM, manages stick calibration, and saves params', async () => {
    useSetupStore.getState().setActiveStep('rc')
    render(<SetupPage />)

    // Streaming enabled on mount
    expect(invoke).toHaveBeenCalledWith('calib_set_rc_stream', { enable: true })

    // Start stick calibration
    const startCalBtn = screen.getByRole('button', { name: /Kalibrasyonu Başlat/i })
    await act(async () => {
      fireEvent.click(startCalBtn)
    })
    expect(invoke).toHaveBeenCalledWith('calib_start_rc')

    // Simulate RC channel data
    act(() => {
      useSetupStore.getState().handleCalibrationEvent({
        type: 'calibRcChannels',
        channels: [1100, 1500, 1900, 1500, 1500, 1500, 1500, 1500],
        rssi: 95,
      })
    })

    expect(screen.getByText('1100 µs')).toBeInTheDocument()
    expect(screen.getByText('RSSI: %95')).toBeInTheDocument()

    // Save trim
    await waitFor(() => {
      expect(screen.getByRole('button', { name: /Merkez Trim Kaydet/i })).toBeInTheDocument()
    })
    const saveTrimBtn = screen.getByRole('button', { name: /Merkez Trim Kaydet/i })
    await act(async () => {
      fireEvent.click(saveTrimBtn)
    })

    // Stop calibration
    const stopCalBtn = screen.getByRole('button', { name: /Kalibrasyonu Bitir/i })
    await act(async () => {
      fireEvent.click(stopCalBtn)
    })
    expect(invoke).toHaveBeenCalledWith('calib_stop_rc')

    // Save RC parameters
    const saveParamsBtn = screen.getByRole('button', { name: /Kumanda Ayarlarını Kaydet/i })
    await act(async () => {
      fireEvent.click(saveParamsBtn)
    })

    expect(useSetupStore.getState().completedSteps.rc).toBe(true)
  })

  it('FlightModesStep: detects active flight mode from mode channel PWM and saves', async () => {
    useSetupStore.getState().setActiveStep('flightModes')
    // Set channel 5 (FLTMODE_CH = 5, index 4) to 1100 µs -> Slot 1
    useSetupStore.setState({
      rcChannels: [1500, 1500, 1500, 1500, 1100, 1500, 1500, 1500],
    })

    render(<SetupPage />)

    // Slot 1 is active (PWM < 1231)
    expect(screen.getByText('AKTİF MOD')).toBeInTheDocument()
    expect(screen.getByText(/Geçerli PWM: 1100 µs/i)).toBeInTheDocument()

    // Save flight modes
    const saveBtn = screen.getByRole('button', { name: /Uçuş Modlarını Kaydet/i })
    fireEvent.click(saveBtn)

    await act(async () => {
      await Promise.resolve()
    })

    expect(useSetupStore.getState().completedSteps.flightModes).toBe(true)
  })

  it('BatteryStep: displays live telemetry and calculates multiplier', async () => {
    useSetupStore.getState().setActiveStep('battery')
    render(<SetupPage />)

    // Readout from telemetry: 15.20 V, 2.10 A, %85
    expect(screen.getByText('15.20 V')).toBeInTheDocument()
    expect(screen.getByText('2.10 A')).toBeInTheDocument()
    expect(screen.getByText('%85')).toBeInTheDocument()

    // Calculate voltage multiplier: multimeter reads 15.5V
    const calcInput = screen.getByPlaceholderText(/Multimetre ile Ölçülen Gerçek Gerilim/i)
    fireEvent.change(calcInput, { target: { value: '15.5' } })

    const calcBtn = screen.getByRole('button', { name: /Yeni Çarpanı Hesapla/i })
    fireEvent.click(calcBtn)

    // Save battery parameters
    const saveBtn = screen.getByRole('button', { name: /Batarya Parametrelerini Kaydet/i })
    fireEvent.click(saveBtn)

    await act(async () => {
      await Promise.resolve()
    })

    expect(useSetupStore.getState().completedSteps.battery).toBe(true)
  })

  it('FailsafeStep: displays failsafe configuration and saves', async () => {
    useSetupStore.getState().setActiveStep('failsafe')
    render(<SetupPage />)

    expect(screen.getByText(/RC Failsafe Eylemi/i)).toBeInTheDocument()
    expect(screen.getByText(/GCS Telemetri Kaybı Failsafe/i)).toBeInTheDocument()

    const saveBtn = screen.getByRole('button', { name: /Failsafe Ayarlarını Kaydet/i })
    fireEvent.click(saveBtn)

    await act(async () => {
      await Promise.resolve()
    })

    expect(useSetupStore.getState().completedSteps.failsafe).toBe(true)
  })

  it('MotorTestStep: enforces disarmed check, caps sliders to 20% and 5s, slide-to-confirm', async () => {
    useSetupStore.getState().setActiveStep('motorTest')
    render(<SetupPage />)

    // Propeller warning is present
    expect(screen.getByText(/PERVANELERİ MUTLAKA ÇIKARIN/i)).toBeInTheDocument()

    // Sliders exist and are capped
    const throttleSlider = screen.getAllByRole('slider')[0]
    expect(throttleSlider).toHaveAttribute('max', '20')

    const durationSlider = screen.getAllByRole('slider')[1]
    expect(durationSlider).toHaveAttribute('max', '5')

    // Disarmed: test button is enabled
    const testBtn = screen.getByRole('button', { name: /Motor Testini Başlat/i })
    expect(testBtn).toBeEnabled()

    // Open confirmation dialog
    fireEvent.click(testBtn)
    expect(screen.getByRole('dialog')).toBeInTheDocument()
    expect(screen.getByTestId('propeller-warning')).toBeInTheDocument()

    // Slide to confirm
    const slideRange = screen.getByTestId('slide-to-confirm')
    fireEvent.change(slideRange, { target: { value: '100' } })

    await act(async () => {
      await Promise.resolve()
    })

    expect(invoke).toHaveBeenCalledWith(
      'cmd_motor_test',
      expect.objectContaining({ motor: 1, throttlePct: 10, durationS: 2 }),
    )

    // Test armed refusal: when armed, test button must be disabled
    act(() => {
      useConnection.setState({
        telemetry: {
          ...(useConnection.getState().telemetry!),
          armed: true,
        },
      })
    })

    await waitFor(() => {
      expect(screen.getByText(i18n.t('setup.motorTest.armedRefusal'))).toBeInTheDocument()
      expect(testBtn).toBeDisabled()
    })
  })

  it('EscStep: requires slide confirmation with propeller warning and writes ESC_CALIBRATION', async () => {
    useSetupStore.getState().setActiveStep('esc')
    render(<SetupPage />)

    // Propeller warning & Hardware pending note
    expect(screen.getByText(/UYARI: ESC kalibrasyonu sırasında/i)).toBeInTheDocument()
    expect(screen.getByText('Donanım bekliyor')).toBeInTheDocument()

    // Click start ESC cal
    const startBtn = screen.getByRole('button', { name: /ESC Kalibrasyonunu Başlat/i })
    fireEvent.click(startBtn)

    // ConfirmDialog opens
    expect(screen.getByRole('dialog')).toBeInTheDocument()
    expect(screen.getByText(/ESC Kalibrasyon Onayı/i)).toBeInTheDocument()

    // Slide to confirm
    const slideRange = screen.getByTestId('slide-to-confirm')
    fireEvent.change(slideRange, { target: { value: '100' } })

    await act(async () => {
      await Promise.resolve()
    })

    expect(useSetupStore.getState().completedSteps.esc).toBe(true)
  })
})
