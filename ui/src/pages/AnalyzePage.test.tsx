import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { AnalyzePage } from './AnalyzePage'
import { useConnection } from '@/store/connection'
import i18n from '@/i18n'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}))

import { invoke } from '@tauri-apps/api/core'

describe('AnalyzePage', () => {
  beforeEach(async () => {
    vi.clearAllMocks()
    ;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {}
    await i18n.changeLanguage('tr')
    useConnection.setState({
      status: 'connected',
      telemetry: {
        systemId: 1,
        armed: true,
        customMode: 4,
        modeName: 'GUIDED',
        heartbeatSignature: 'verified',
        rollDeg: 1.2,
        pitchDeg: -0.5,
        yawDeg: 180.0,
        lat: 41.0,
        lon: 29.0,
        altRelM: 25.4,
        headingDeg: 180,
        groundspeedMs: 12.3,
        climbMs: 0.5,
        gpsFix: '3D_FIX',
        satellites: 14,
        hdop: 0.8,
        batteryVoltageV: 15.6,
        batteryCurrentA: 18.2,
        batteryRemainingPct: 85,
        homeLat: 41.0,
        homeLon: 29.0,
        homeAltM: 100.0,
      },
      stats: {
        rxPackets: 1000,
        txPackets: 200,
        lostPackets: 2,
        lossPercent: 0.2,
        rxBytesPerSec: 2500,
        rejectedUnsigned: 0,
        rejectedBadSignature: 0,
        rejectedMavlink1: 0,
      },
    })

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'inspector_stats') {
        return [
          {
            messageId: 30,
            name: 'ATTITUDE',
            count: 500,
            rateHz: 20.0,
            lastReceivedMsAgo: 50,
            lastJson: '{\n  "message": "ATTITUDE",\n  "roll": 1.2\n}',
          },
          {
            messageId: 0,
            name: 'HEARTBEAT',
            count: 25,
            rateHz: 1.0,
            lastReceivedMsAgo: 950,
            lastJson: '{\n  "message": "HEARTBEAT"\n}',
          },
        ]
      }
      if (cmd === 'logs_list') {
        return [
          {
            id: 1,
            numLogs: 2,
            lastLogNum: 2,
            timeUtc: 1700000000,
            size: 1048576, // 1 MB
          },
          {
            id: 2,
            numLogs: 2,
            lastLogNum: 2,
            timeUtc: 1700003600,
            size: 2097152, // 2 MB
          },
        ]
      }
      if (cmd === 'logs_download') {
        return undefined
      }
      if (cmd === 'logs_progress') {
        return {
          id: 1,
          totalBytes: 1048576,
          receivedBytes: 524288,
          pct: 50.0,
          status: 'downloading',
        }
      }
      if (cmd === 'logs_cancel') {
        return undefined
      }
      return null
    })
  })

  it('renders all three analyze tabs', () => {
    render(<AnalyzePage />)
    expect(screen.getByText('MAVLink Denetçisi')).toBeInTheDocument()
    expect(screen.getByText('Canlı Grafik')).toBeInTheDocument()
    expect(screen.getByText('Log İndirici')).toBeInTheDocument()
  })

  it('displays MAVLink inspector stats and opens JSON modal on click', async () => {
    render(<AnalyzePage />)

    await waitFor(() => {
      expect(screen.getByText('ATTITUDE')).toBeInTheDocument()
      expect(screen.getByText('HEARTBEAT')).toBeInTheDocument()
      expect(screen.getByText('20.0 Hz')).toBeInTheDocument()
    })

    // Filter messages
    const filterInput = screen.getByPlaceholderText('Mesaj adı veya ID ara…')
    fireEvent.change(filterInput, { target: { value: 'ATT' } })

    expect(screen.getByText('ATTITUDE')).toBeInTheDocument()
    expect(screen.queryByText('HEARTBEAT')).not.toBeInTheDocument()

    // Click row to open modal
    fireEvent.click(screen.getByText('ATTITUDE'))

    await waitFor(() => {
      expect(screen.getByText('Mesaj İçeriği (JSON)')).toBeInTheDocument()
      expect(screen.getByText(/"message": "ATTITUDE"/)).toBeInTheDocument()
    })
  })

  it('switches to live plot and toggles fields', () => {
    render(<AnalyzePage />)

    fireEvent.click(screen.getByText('Canlı Grafik'))

    expect(screen.getByText('Canlı Telemetri Grafiği')).toBeInTheDocument()
    expect(screen.getByText('Durdur')).toBeInTheDocument()
    expect(screen.getByText('Temizle')).toBeInTheDocument()

    // Toggle fields
    const climbBtn = screen.getByRole('button', { name: /Tırmanma/ })
    fireEvent.click(climbBtn)

    // Toggle Pause
    const pauseBtn = screen.getByText('Durdur')
    fireEvent.click(pauseBtn)
    expect(screen.getByText('Devam Et')).toBeInTheDocument()
  })

  it('switches to log downloader, lists logs, and triggers download', async () => {
    render(<AnalyzePage />)

    fireEvent.click(screen.getByText('Log İndirici'))

    expect(screen.getByText('DataFlash Log İndirici')).toBeInTheDocument()

    // Click list logs
    const listBtn = screen.getByText('Log Listesini Getir')
    fireEvent.click(listBtn)

    await waitFor(() => {
      expect(screen.getByText('#1')).toBeInTheDocument()
      expect(screen.getByText('1.00 MB')).toBeInTheDocument()
      expect(screen.getByText('#2')).toBeInTheDocument()
      expect(screen.getByText('2.00 MB')).toBeInTheDocument()
    })

    // Click download on log 1
    const downloadBtns = screen.getAllByText('İndir')
    fireEvent.click(downloadBtns[0])

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith('logs_download', expect.objectContaining({ id: 1, size: 1048576 }))
    })
  })
})
