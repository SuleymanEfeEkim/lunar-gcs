import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import i18n from '@/i18n'
import tr from '@/i18n/locales/tr.json'
import { useConnection } from '@/store/connection'
import { ConnectionCard } from './ConnectionCard'
import { TelemetryCard } from './TelemetryCard'
import { LinkCard } from './LinkCard'
import { StatusTextLog } from './StatusTextLog'
import { SecurityAlerts } from './SecurityAlerts'
import { CriticalAlertStrip } from './CriticalAlertStrip'
import { ConfirmDialog } from './ConfirmDialog'
import { TopBar } from '@/components/layout/TopBar'

describe('Fly demo panels', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
  })

  afterEach(() => {
    useConnection.setState(useConnection.getInitialState())
  })

  it('idle: ConnectionCard shows Connect button and "Bağlı değil"', () => {
    useConnection.setState(useConnection.getInitialState())
    render(<ConnectionCard />)

    expect(screen.getByRole('button', { name: tr.connection.connect })).toBeInTheDocument()
    expect(screen.getByText(/Bağlı değil/)).toBeInTheDocument()
  })

  it('connected with telemetry: TelemetryCard shows GUIDED, DISARMED, 10; TopBar shows GUIDED', () => {
    useConnection.setState({
      status: 'connected',
      telemetryAt: Date.now(),
      telemetry: {
        systemId: 1,
        armed: false,
        customMode: 4,
        modeName: 'GUIDED',
        heartbeatSignature: 'verified',
        rollDeg: 1.2,
        pitchDeg: -0.5,
        yawDeg: 120.0,
        lat: 41.0082376,
        lon: 28.9783589,
        altRelM: 15.4,
        headingDeg: 120,
        groundspeedMs: 5.2,
        climbMs: 0.1,
        gpsFix: '3D_FIX',
        satellites: 10,
        hdop: 0.85,
        batteryVoltageV: 16.2,
        batteryCurrentA: 12.4,
        batteryRemainingPct: 82,
        homeLat: 41.008,
        homeLon: 28.978,
        homeAltM: 30.0,
      },
    })

    const { unmount: unmountTel } = render(<TelemetryCard />)
    expect(screen.getByText('GUIDED')).toBeInTheDocument()
    expect(screen.getByText('DISARMED')).toBeInTheDocument()
    expect(screen.getByText('10')).toBeInTheDocument()
    unmountTel()

    const { unmount: unmountTop } = render(<TopBar />)
    expect(screen.getByText('GUIDED')).toBeInTheDocument()
    unmountTop()
  })

  it('null telemetry fields render "—" (not 0)', () => {
    useConnection.setState({
      status: 'connected',
      telemetry: {
        systemId: null,
        armed: null,
        customMode: null,
        modeName: null,
        heartbeatSignature: null,
        rollDeg: null,
        pitchDeg: null,
        yawDeg: null,
        lat: null,
        lon: null,
        altRelM: null,
        headingDeg: null,
        groundspeedMs: null,
        climbMs: null,
        gpsFix: null,
        satellites: null,
        hdop: null,
        batteryVoltageV: null,
        batteryCurrentA: null,
        batteryRemainingPct: null,
        homeLat: null,
        homeLon: null,
        homeAltM: null,
      },
    })

    render(<TelemetryCard />)

    const dashes = screen.getAllByText('—')
    expect(dashes.length).toBeGreaterThanOrEqual(10)
    expect(screen.queryByText('0')).not.toBeInTheDocument()
    expect(screen.queryByText('0.0')).not.toBeInTheDocument()
  })

  it('one unsigned alert renders "İmzasız paket reddedildi" and the TopBar warnings count 1', () => {
    useConnection.setState({
      alerts: [
        {
          id: 1,
          at: Date.now(),
          systemId: 1,
          componentId: 1,
          reason: 'unsigned',
          count: 1,
          messageId: 76,
        },
      ],
    })

    const { unmount: unmountAlerts } = render(<SecurityAlerts />)
    expect(screen.getByText('İmzasız paket reddedildi')).toBeInTheDocument()
    unmountAlerts()

    const { unmount: unmountTop } = render(<TopBar />)
    expect(screen.getByTestId('messages-count')).toHaveTextContent('1')
    expect(screen.getByTitle('Mesajlar ve uyarılar')).toBeInTheDocument()
    unmountTop()
  })

  it('renders foreignGcs alert with danger style', () => {
    useConnection.setState({
      alerts: [
        {
          id: 1,
          at: Date.now(),
          kind: 'foreignGcs',
          severity: 'danger',
          systemId: 255,
          componentId: 190,
        },
      ],
    })

    render(<SecurityAlerts />)
    expect(screen.getByText('Yabancı GCS tespit edildi')).toBeInTheDocument()
    expect(
      screen.getByText('sysid 255/compid 190 bu bağlantıda HEARTBEAT gönderiyor'),
    ).toBeInTheDocument()
  })

  it('renders unexpected modeChanged alert with warning style', () => {
    useConnection.setState({
      alerts: [
        {
          id: 2,
          at: Date.now(),
          kind: 'modeChanged',
          severity: 'warn',
          from: 0,
          to: 4,
          fromName: 'STABILIZE',
          toName: 'GUIDED',
          expected: false,
        },
      ],
    })

    render(<SecurityAlerts />)
    expect(screen.getByText('Mod değişti: STABILIZE → GUIDED')).toBeInTheDocument()
    expect(
      screen.getByText('GCS isteği yok: failsafe, RC anahtarı veya yabancı GCS'),
    ).toBeInTheDocument()
  })

  it('CriticalAlertStrip: renders connection lost when status is lost', () => {
    useConnection.setState({
      status: 'lost',
      lostSilentForS: 4,
      lostAt: Date.now(),
    })

    render(<CriticalAlertStrip />)
    expect(screen.getByText(/Bağlantı koptu/)).toBeInTheDocument()
  })

  it('CriticalAlertStrip: renders newest danger alert and dismiss hides it', () => {
    useConnection.setState({
      status: 'connected',
      alerts: [
        {
          id: 10,
          at: Date.now(),
          kind: 'foreignGcs',
          severity: 'danger',
          systemId: 255,
          componentId: 190,
        },
      ],
    })

    const { unmount } = render(<CriticalAlertStrip />)
    expect(screen.getByText('Yabancı GCS tespit edildi')).toBeInTheDocument()

    // Dismiss
    const dismissBtn = screen.getByRole('button', { name: tr.alerts.dismiss })
    fireEvent.click(dismissBtn)

    expect(screen.queryByText('Yabancı GCS tespit edildi')).not.toBeInTheDocument()
    unmount()
  })

  it('groups duplicate alerts: increments repeatCount and TopBar shows group count', () => {
    useConnection.setState({
      alerts: [
        {
          id: 1,
          at: Date.now() - 5000,
          systemId: 1,
          componentId: 1,
          reason: 'unsigned',
          count: 1,
          messageId: 76,
          repeatCount: 5,
        },
      ],
    })

    const { unmount: unmountAlerts } = render(<SecurityAlerts />)
    expect(screen.getByText('×5')).toBeInTheDocument()
    expect(screen.getByText(/son: \d\d:\d\d:\d\d/)).toBeInTheDocument()
    unmountAlerts()

    const { unmount: unmountTop } = render(<TopBar />)
    expect(screen.getByTestId('messages-count')).toHaveTextContent('1')
    unmountTop()
  })

  it('ConfirmDialog: when blocked, renders "Geliştirici ayarlarını aç" button and rejection reasons', () => {
    let navigated = false
    window.addEventListener('navigate-tab', () => {
      navigated = true
    })

    render(
      <ConfirmDialog
        open={true}
        onClose={() => {}}
        onConfirm={() => {}}
        title="Motorları Başlat (ARM)"
        consequence="Pervaneler dönmeye başlayacak"
        blockers={['İmzasız bağlantı']}
        allowBlockedOverride={false}
        rejectionReasons={['PreArm: Compass not calibrated', 'PreArm: Bad AHRS']}
      />,
    )

    expect(screen.getByText('Geliştirici ayarlarını aç')).toBeInTheDocument()
    expect(screen.getByText('PreArm: Compass not calibrated')).toBeInTheDocument()
    expect(screen.getByText('PreArm: Bad AHRS')).toBeInTheDocument()

    const btn = screen.getByTestId('open-dev-settings-button')
    fireEvent.click(btn)
    expect(navigated).toBe(true)
  })

  it('LinkCard: renders real packet numbers and no latency row', () => {
    useConnection.setState({
      status: 'connected',
      stats: {
        rxPackets: 1250,
        txPackets: 340,
        lostPackets: 5,
        lossPercent: 0.4,
        rxBytesPerSec: 1024,
        rejectedUnsigned: 2,
        rejectedBadSignature: 1,
        rejectedMavlink1: 0,
      },
    })

    render(<LinkCard />)

    expect(screen.getByText('1250')).toBeInTheDocument()
    expect(screen.getByText('5')).toBeInTheDocument()
    expect(screen.getByText('0.4')).toBeInTheDocument()
    expect(screen.getByText('1.0')).toBeInTheDocument()
    expect(screen.getByText('2 / 1 / 0')).toBeInTheDocument()
    // No latency label anywhere
    expect(screen.queryByText(/Gecikme|Latency/i)).not.toBeInTheDocument()
  })

  it('StatusTextLog: renders GCS badge for source gcs', () => {
    useConnection.setState({
      statusTexts: [
        {
          id: 1,
          at: Date.now(),
          severity: 6,
          text: 'Arm isteği gönderildi',
          source: 'gcs',
        },
      ],
    })

    render(<StatusTextLog />)
    expect(screen.getByTestId('gcs-tag')).toHaveTextContent('GCS')
    expect(screen.getByText('Arm isteği gönderildi')).toBeInTheDocument()
  })
})
