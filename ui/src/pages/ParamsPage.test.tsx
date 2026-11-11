import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { ParamsPage } from './ParamsPage'
import { useParamsStore } from '@/store/params'
import type { UiParam, FailsafeIssue } from '@/lib/params'
import i18n from '@/i18n'

const mockParams: UiParam[] = [
  {
    name: 'ARMING_CHECK',
    value: 1,
    rawF32: 1,
    paramType: 2, // UINT8
    index: 0,
    isProtected: true,
    metadata: {
      name: 'ARMING_CHECK',
      humanName: 'Arming Check Bitmask',
      documentation: 'Pre-arm checks to perform',
      user: 'Standard',
      units: null,
      range: [0, 65535],
      rebootRequired: false,
    },
  },
  {
    name: 'FS_THR_ENABLE',
    value: 1,
    rawF32: 1,
    paramType: 2,
    index: 1,
    isProtected: true,
    metadata: {
      name: 'FS_THR_ENABLE',
      humanName: 'Throttle Failsafe Enable',
      documentation: 'What to do on RC loss',
      user: 'Standard',
      units: null,
      values: [
        [0, 'Disabled'],
        [1, 'Enabled Always RTL'],
        [2, 'Enabled Continue with Mission in Auto'],
      ],
      rebootRequired: false,
    },
  },
  {
    name: 'RTL_ALT',
    value: 1500,
    rawF32: 1500,
    paramType: 9, // REAL32
    index: 2,
    isProtected: false,
    metadata: {
      name: 'RTL_ALT',
      humanName: 'RTL Altitude',
      documentation: 'Altitude in cm to return to home',
      user: 'Standard',
      units: 'cm',
      range: [0, 8000],
      rebootRequired: false,
    },
  },
  {
    name: 'MOT_SPIN_ARM',
    value: 0.15,
    rawF32: 0.15,
    paramType: 9,
    index: 3,
    isProtected: true,
    metadata: {
      name: 'MOT_SPIN_ARM',
      humanName: 'Motors Armed Spin',
      documentation: 'Point at which motors spin when armed',
      user: 'Advanced',
      units: '%',
      range: [0, 0.5],
      rebootRequired: true,
    },
  },
]

describe('ParamsPage and Components', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    useParamsStore.getState().reset()
    useParamsStore.setState({
      params: mockParams,
      pullStatus: { status: 'complete', total: mockParams.length },
      failsafeIssues: [],
    })
  })

  afterEach(() => {
    useParamsStore.getState().reset()
  })

  it('renders rows from store in the virtual table', () => {
    render(<ParamsPage />)

    expect(screen.getByText('ARMING_CHECK')).toBeInTheDocument()
    expect(screen.getByText('FS_THR_ENABLE')).toBeInTheDocument()
    expect(screen.getByText('RTL_ALT')).toBeInTheDocument()
    expect(screen.getByText('MOT_SPIN_ARM')).toBeInTheDocument()
  })

  it('filters rows correctly with search input', () => {
    render(<ParamsPage />)

    const searchInput = screen.getByPlaceholderText('İsim, görünen ad veya açıklama ile ara…')
    fireEvent.change(searchInput, { target: { value: 'RTL' } })

    expect(screen.getByText('RTL_ALT')).toBeInTheDocument()
    expect(screen.queryByText('ARMING_CHECK')).not.toBeInTheDocument()
    expect(screen.queryByText('FS_THR_ENABLE')).not.toBeInTheDocument()

    // Clear search query
    fireEvent.change(searchInput, { target: { value: '' } })
    expect(screen.getByText('ARMING_CHECK')).toBeInTheDocument()
  })

  it('editing a parameter marks row dirty and displays write button', () => {
    render(<ParamsPage />)

    // Initially no Write (N) button
    expect(screen.queryByText(/Yaz \(/)).not.toBeInTheDocument()

    // Edit RTL_ALT
    act(() => {
      useParamsStore.getState().setDraftValue('RTL_ALT', 2000)
    })

    // Write (1) button appears
    expect(screen.getByText('Yaz (1)')).toBeInTheDocument()

    // Reverting draft removes dirty status
    act(() => {
      useParamsStore.getState().revertDraft('RTL_ALT')
    })
    expect(screen.queryByText(/Yaz \(/)).not.toBeInTheDocument()
  })

  it('protected param write shows confirmation dialog requirement', () => {
    render(<ParamsPage />)

    // Edit protected ARMING_CHECK
    act(() => {
      useParamsStore.getState().setDraftValue('ARMING_CHECK', 0)
    })

    const writeBtn = screen.getByText('Yaz (1)')
    expect(writeBtn).toBeInTheDocument()

    fireEvent.click(writeBtn)

    // Critical confirmation modal appears
    expect(screen.getByRole('dialog', { name: 'Kritik Güvenlik Parametresi Onayı' })).toBeInTheDocument()
    expect(
      screen.getByText('Riskleri anladım, kritik parametreleri araca yazmayı onaylıyorum.'),
    ).toBeInTheDocument()

    // The confirm button is disabled until checkbox is checked
    const confirmWriteBtn = screen.getByRole('button', { name: 'Onayla ve Yaz' })
    expect(confirmWriteBtn).toBeDisabled()

    const checkbox = screen.getByRole('checkbox', {
      name: 'Riskleri anladım, kritik parametreleri araca yazmayı onaylıyorum.',
    })
    fireEvent.click(checkbox)
    expect(confirmWriteBtn).not.toBeDisabled()
  })

  it('failsafe panel displays danger and warn issues with severity badge', () => {
    const issues: FailsafeIssue[] = [
      {
        param: 'FS_THR_ENABLE',
        currentValue: 0,
        severity: 'danger',
        messageTr: 'Gaz (RC) failsafe devre dışı (FS_THR_ENABLE = 0)',
      },
      {
        param: 'FENCE_ENABLE',
        currentValue: 0,
        severity: 'warn',
        messageTr: 'Geofence devre dışı (FENCE_ENABLE = 0)',
      },
    ]

    useParamsStore.setState({ failsafeIssues: issues })

    render(<ParamsPage />)

    expect(screen.getByText('Pre-arm Failsafe Güvenlik Kontrolleri')).toBeInTheDocument()
    expect(screen.getByText('1 Tehlike')).toBeInTheDocument()
    expect(screen.getByText('1 Uyarı')).toBeInTheDocument()
    expect(
      screen.getByText('Gaz (RC) failsafe devre dışı (FS_THR_ENABLE = 0)'),
    ).toBeInTheDocument()
    expect(
      screen.getByText('Geofence devre dışı (FENCE_ENABLE = 0)'),
    ).toBeInTheDocument()
  })

  it('filter chips filter standard, advanced, and protected params', () => {
    render(<ParamsPage />)

    // Click "Korumalı" (Protected)
    const protectedChip = screen.getByRole('radio', { name: /Korumalı/ })
    fireEvent.click(protectedChip)

    expect(screen.getByText('ARMING_CHECK')).toBeInTheDocument()
    expect(screen.getByText('FS_THR_ENABLE')).toBeInTheDocument()
    expect(screen.getByText('MOT_SPIN_ARM')).toBeInTheDocument()
    expect(screen.queryByText('RTL_ALT')).not.toBeInTheDocument()

    // Click "Gelişmiş" (Advanced)
    const advancedChip = screen.getByRole('radio', { name: /Gelişmiş/ })
    fireEvent.click(advancedChip)

    expect(screen.getByText('MOT_SPIN_ARM')).toBeInTheDocument()
    expect(screen.queryByText('ARMING_CHECK')).not.toBeInTheDocument()
    expect(screen.queryByText('RTL_ALT')).not.toBeInTheDocument()
  })

  it('opens diff dialog when importing or comparing cache', () => {
    render(<ParamsPage />)

    act(() => {
      useParamsStore.getState().openDiff(
        [
          {
            name: 'RTL_ALT',
            currentValue: 1500,
            fileValue: 2000,
            isProtected: false,
          },
        ],
        'Test Diff Dialog',
      )
    })

    expect(screen.getByRole('dialog', { name: 'Test Diff Dialog' })).toBeInTheDocument()
    expect(screen.getByText('2000')).toBeInTheDocument()
  })

  it('store with 1434 synthetic params renders, search narrows, and virtualisation renders < 100 DOM rows', () => {
    const syntheticParams: UiParam[] = Array.from({ length: 1434 }, (_, i) => ({
      name: i === 42 ? 'SPECIAL_PARAM' : `PARAM_${i}`,
      value: i * 1.5,
      rawF32: i * 1.5,
      paramType: 9,
      index: i,
      isProtected: i % 10 === 0,
      metadata: {
        name: i === 42 ? 'SPECIAL_PARAM' : `PARAM_${i}`,
        humanName: i === 42 ? 'Special Test Parameter' : `Parameter ${i}`,
        documentation: `Documentation for param ${i}`,
        user: i % 2 === 0 ? 'Standard' : 'Advanced',
        units: null,
        rebootRequired: false,
      },
    }))

    act(() => {
      useParamsStore.setState({
        params: syntheticParams,
        pullStatus: { status: 'complete', total: 1434 },
      })
    })

    const { container } = render(<ParamsPage />)

    // Verify count label displays 1434 parametre
    expect(screen.getByText(/1434 parametre/)).toBeInTheDocument()

    // Virtualization check: DOM rows in the table should be < 100
    const rows = container.querySelectorAll('[role="row"]')
    expect(rows.length).toBeLessThan(100)
    expect(rows.length).toBeGreaterThan(0)

    // Search narrows to the single matching item
    const searchInput = screen.getByPlaceholderText('İsim, görünen ad veya açıklama ile ara…')
    fireEvent.change(searchInput, { target: { value: 'SPECIAL' } })

    expect(screen.getByText('SPECIAL_PARAM')).toBeInTheDocument()
    const narrowedRows = container.querySelectorAll('[role="row"]')
    expect(narrowedRows.length).toBe(1)
  })
})
