import React, { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import {
  AlertCircle,
  Check,
  ChevronDown,
  Loader2,
  Lock,
  LockOpen,
  SlidersHorizontal,
} from 'lucide-react'
import {
  formatPortLabel,
  listSerialPorts,
  listSigningKeys,
  type KeyInfo,
  type PortInfo,
} from '@/lib/telemetry'
import { useConnection } from '@/store/connection'
import { useSettingsStore, type ConnectionProfile } from '@/store/settings'
import { showToast } from '@/lib/toast'
import { ToastContainer } from './Toast'
import { cn } from '@/lib/utils'

const SERIAL_BAUDS = [
  '115200',
  '57600',
  '921600',
  '460800',
  '230400',
  '38400',
  '19200',
  '9600',
] as const

const STORAGE_KEY_PORT = 'lunaruav.connection.selectedPort'
const STORAGE_KEY_BAUD_PREFIX = 'lunaruav.connection.baud.'
const STORAGE_KEY_ADDR_UDP = 'lunaruav.connection.addr.udp'
const STORAGE_KEY_ADDR_UDPOUT = 'lunaruav.connection.addr.udpout'
const STORAGE_KEY_ADDR_TCP = 'lunaruav.connection.addr.tcp'
const STORAGE_KEY_SIGNING = 'lunaruav.connection.signingEnabled'

export interface ConnectionBarProps {
  className?: string
  /** Force collapsed layout regardless of window width */
  forceCollapsed?: boolean
}

export function ConnectionBar({ className, forceCollapsed = false }: ConnectionBarProps = {}) {
  const { t } = useTranslation()

  // Real connection store
  const status = useConnection((s) => s.status)
  const link = useConnection((s) => s.link)
  const signing = useConnection((s) => s.signing)
  const vehicle = useConnection((s) => s.vehicle)
  const error = useConnection((s) => s.error)
  const connect = useConnection((s) => s.connect)
  const disconnect = useConnection((s) => s.disconnect)

  const profiles = useSettingsStore((s) => s.profiles)

  // Discovered ports & keys
  const [ports, setPorts] = useState<PortInfo[]>([])
  const [keys, setKeys] = useState<KeyInfo[]>([])

  // Selection states
  // 'auto' | portName | 'udp' | 'udpout' | 'tcp' | `profile:${id}`
  const [selectedPortKey, setSelectedPortKey] = useState<string>(() => {
    try {
      return localStorage.getItem(STORAGE_KEY_PORT) || 'auto'
    } catch {
      return 'auto'
    }
  })

  // Restore baud / address for the remembered selection (not a fixed UDP default).
  const [baud, setBaud] = useState<string>(() => {
    try {
      return localStorage.getItem(`${STORAGE_KEY_BAUD_PREFIX}${selectedPortKey}`) || '115200'
    } catch {
      return '115200'
    }
  })
  const [networkAddress, setNetworkAddress] = useState<string>(() => {
    const read = (key: string, fallback: string) => {
      try {
        return localStorage.getItem(key) || fallback
      } catch {
        return fallback
      }
    }
    if (selectedPortKey === 'udpout') return read(STORAGE_KEY_ADDR_UDPOUT, '192.168.4.1:14550')
    if (selectedPortKey === 'tcp') return read(STORAGE_KEY_ADDR_TCP, '127.0.0.1:5760')
    if (selectedPortKey.startsWith('profile:')) {
      const prof = profiles.find((p) => p.id === selectedPortKey.replace('profile:', ''))
      if (prof) return prof.address
    }
    return read(STORAGE_KEY_ADDR_UDP, '0.0.0.0:14550')
  })
  const [signingEnabled, setSigningEnabled] = useState<boolean>(() => {
    try {
      return localStorage.getItem(STORAGE_KEY_SIGNING) === '1'
    } catch {
      return false
    }
  })

  // Validation & UI states
  const [addressError, setAddressError] = useState<string | null>(null)
  const [windowWidth, setWindowWidth] = useState<number>(() =>
    typeof window !== 'undefined' ? window.innerWidth : 1280,
  )

  // Popover state for collapsed mode (< 1200px)
  const [popoverOpen, setPopoverOpen] = useState(false)
  const popoverTriggerRef = useRef<HTMLButtonElement | null>(null)
  const popoverRef = useRef<HTMLDivElement | null>(null)
  const [popoverPos, setPopoverPos] = useState({ top: 0, left: 0 })

  // Waiting elapsed seconds counter
  const [waitingElapsed, setWaitingElapsed] = useState(0)

  // 1. Window resize listener
  useEffect(() => {
    const handleResize = () => setWindowWidth(window.innerWidth)
    window.addEventListener('resize', handleResize)
    return () => window.removeEventListener('resize', handleResize)
  }, [])

  // 2. Refresh serial ports helper
  const refreshPorts = async () => {
    try {
      const res = await listSerialPorts()
      setPorts(res)
      return res
    } catch {
      return []
    }
  }



  // 4. Initial fetch and 2-second idle poll
  useEffect(() => {
    let mounted = true
    listSerialPorts()
      .then((res) => {
        if (mounted) setPorts(res)
      })
      .catch(() => {})
    listSigningKeys()
      .then((res) => {
        if (mounted) setKeys(res)
      })
      .catch(() => {})

    if (status !== 'idle') {
      return () => {
        mounted = false
      }
    }

    const interval = setInterval(() => {
      listSerialPorts()
        .then((res) => {
          if (mounted) setPorts(res)
        })
        .catch(() => {})
    }, 2000)

    return () => {
      mounted = false
      clearInterval(interval)
    }
  }, [status])

  // 5. Track waiting state elapsed seconds
  useEffect(() => {
    if (status !== 'waiting') return
    const start = Date.now()
    const timer = setInterval(() => {
      setWaitingElapsed(Math.floor((Date.now() - start) / 1000))
    }, 1000)
    return () => {
      clearInterval(timer)
      setWaitingElapsed(0)
    }
  }, [status])

  // 6. Surface store errors as Turkish toasts
  const lastErrorRef = useRef<string | null>(null)
  useEffect(() => {
    if (error && error.messageTr && error.messageTr !== lastErrorRef.current) {
      lastErrorRef.current = error.messageTr
      showToast(error.messageTr, 'error')
    } else if (!error) {
      lastErrorRef.current = null
    }
  }, [error])

  const handlePortChange = (key: string) => {
    setSelectedPortKey(key)
    setAddressError(null)
    try {
      localStorage.setItem(STORAGE_KEY_PORT, key)
    } catch {
      // ignore
    }

    if (key === 'udp') {
      const saved = localStorage.getItem(STORAGE_KEY_ADDR_UDP) || '0.0.0.0:14550'
      setNetworkAddress(saved)
    } else if (key === 'udpout') {
      const saved = localStorage.getItem(STORAGE_KEY_ADDR_UDPOUT) || '192.168.4.1:14550'
      setNetworkAddress(saved)
    } else if (key === 'tcp') {
      const saved = localStorage.getItem(STORAGE_KEY_ADDR_TCP) || '127.0.0.1:5760'
      setNetworkAddress(saved)
    } else if (key.startsWith('profile:')) {
      const profId = key.replace('profile:', '')
      const prof = profiles.find((p) => p.id === profId)
      if (prof) {
        setNetworkAddress(prof.address)
      }
    } else if (key === 'auto') {
      const savedBaud = localStorage.getItem(`${STORAGE_KEY_BAUD_PREFIX}auto`) || '115200'
      setBaud(savedBaud)
    } else {
      // Serial port selected: check if radio
      const matchedPort = ports.find((p) => p.name === key)
      const isRadio = matchedPort?.kind === 'radio'
      const defaultForPort = isRadio ? '57600' : '115200'
      const savedBaud =
        localStorage.getItem(`${STORAGE_KEY_BAUD_PREFIX}${key}`) || defaultForPort
      setBaud(savedBaud)
    }
  }

  const handleBaudChange = (newBaud: string) => {
    setBaud(newBaud)
    try {
      localStorage.setItem(`${STORAGE_KEY_BAUD_PREFIX}${selectedPortKey}`, newBaud)
    } catch {
      // ignore
    }
  }

  const handleAddressChange = (newAddr: string) => {
    setNetworkAddress(newAddr)
    setAddressError(null)
    try {
      if (selectedPortKey === 'udp') {
        localStorage.setItem(STORAGE_KEY_ADDR_UDP, newAddr)
      } else if (selectedPortKey === 'udpout') {
        localStorage.setItem(STORAGE_KEY_ADDR_UDPOUT, newAddr)
      } else if (selectedPortKey === 'tcp') {
        localStorage.setItem(STORAGE_KEY_ADDR_TCP, newAddr)
      }
    } catch {
      // ignore
    }
  }

  const handleToggleSigning = () => {
    const next = !signingEnabled
    setSigningEnabled(next)
    try {
      localStorage.setItem(STORAGE_KEY_SIGNING, next ? '1' : '0')
    } catch {
      // ignore
    }
  }

  // Address validation: checks host:port format
  const validateHostPort = (addr: string): boolean => {
    const trimmed = addr.trim()
    const match = trimmed.match(/^([a-zA-Z0-9.\-_]+|\[[a-fA-F0-9:]+\]):([0-9]{1,5})$/)
    if (!match) return false
    const portNum = Number.parseInt(match[2], 10)
    return portNum >= 1 && portNum <= 65535
  }

  // 8. Connect handler
  const handleConnect = async () => {
    if (status !== 'idle') return

    // Pick key name if signing is toggled on and keys exist
    const keyName = signingEnabled && keys.length > 0 ? keys[0].name : null

    // Determine target link string
    let targetLink: string

    if (selectedPortKey === 'auto') {
      // 1. OTOMATİK: picks first autopilot, else first telemetry radio
      const freshPorts = await refreshPorts()
      const autopilot = freshPorts.find(
        (p) =>
          (p.kind === 'autopilot' || Boolean(p.autopilot)) &&
          !p.autopilot?.toLowerCase().includes('bootloader'),
      )
      const radio = freshPorts.find((p) => p.kind === 'radio')
      const chosen = autopilot || radio

      if (!chosen) {
        showToast(t('connection.noVehicleFound', 'Araç bulunamadı'), 'error')
        return
      }

      // If radio chosen and baud is still default 115200, use radio default 57600
      const portBaud = chosen.kind === 'radio' && baud === '115200' ? '57600' : baud
      targetLink = `serial:${chosen.name}:${portBaud}`
    } else if (selectedPortKey === 'udp') {
      const trimmed = networkAddress.trim()
      if (!validateHostPort(trimmed)) {
        setAddressError(
          t('connection.invalidAddressInline', { example: '0.0.0.0:14550' }) ||
            'Geçersiz host:port adresi (örnek: 0.0.0.0:14550)',
        )
        return
      }
      targetLink = `udp:${trimmed}`
    } else if (selectedPortKey === 'udpout') {
      const trimmed = networkAddress.trim()
      if (!validateHostPort(trimmed)) {
        setAddressError(
          t('connection.invalidAddressInline', { example: '192.168.4.1:14550' }) ||
            'Geçersiz host:port adresi (örnek: 192.168.4.1:14550)',
        )
        return
      }
      targetLink = `udpout:${trimmed}`
    } else if (selectedPortKey === 'tcp') {
      const trimmed = networkAddress.trim()
      if (!validateHostPort(trimmed)) {
        setAddressError(
          t('connection.invalidAddressInline', { example: '127.0.0.1:5760' }) ||
            'Geçersiz host:port adresi (örnek: 127.0.0.1:5760)',
        )
        return
      }
      targetLink = `tcp:${trimmed}`
    } else if (selectedPortKey.startsWith('profile:')) {
      const profId = selectedPortKey.replace('profile:', '')
      const prof = profiles.find((p) => p.id === profId)
      if (!prof) {
        showToast('Profil bulunamadı', 'error')
        return
      }
      targetLink = prof.address
    } else {
      // Named serial port
      targetLink = `serial:${selectedPortKey}:${baud}`
    }

    setAddressError(null)
    setPopoverOpen(false)

    try {
      await connect(targetLink, keyName)
      const err = useConnection.getState().error
      if (err) {
        showToast(err.messageTr, 'error')
      }
    } catch (e: unknown) {
      if (typeof e === 'object' && e !== null && 'messageTr' in e) {
        showToast(String((e as { messageTr: string }).messageTr), 'error')
      } else {
        showToast('Bağlantı açılamadı', 'error')
      }
    }
  }

  // Keyboard Enter handler
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      e.preventDefault()
      handleConnect()
    }
  }

  // Popover positioning
  const updatePopoverPos = () => {
    if (!popoverTriggerRef.current) return
    const rect = popoverTriggerRef.current.getBoundingClientRect()
    const width = 280
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8))
    setPopoverPos({
      top: rect.bottom + 6,
      left,
    })
  }

  const togglePopover = () => {
    if (!popoverOpen) {
      updatePopoverPos()
      setPopoverOpen(true)
    } else {
      setPopoverOpen(false)
    }
  }

  // Close popover on click outside or Esc
  useEffect(() => {
    if (!popoverOpen) return
    const handleClickOutside = (e: MouseEvent) => {
      const target = e.target as Node
      if (
        popoverRef.current &&
        !popoverRef.current.contains(target) &&
        popoverTriggerRef.current &&
        !popoverTriggerRef.current.contains(target)
      ) {
        setPopoverOpen(false)
      }
    }
    const handleEsc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setPopoverOpen(false)
        popoverTriggerRef.current?.focus()
      }
    }
    window.addEventListener('mousedown', handleClickOutside)
    window.addEventListener('keydown', handleEsc)
    return () => {
      window.removeEventListener('mousedown', handleClickOutside)
      window.removeEventListener('keydown', handleEsc)
    }
  }, [popoverOpen])

  const isCollapsed = forceCollapsed || windowWidth < 1200
  const isNetwork =
    selectedPortKey === 'udp' ||
    selectedPortKey === 'udpout' ||
    selectedPortKey === 'tcp' ||
    (selectedPortKey.startsWith('profile:') &&
      !profiles
        .find((p) => p.id === selectedPortKey.replace('profile:', ''))
        ?.address.startsWith('serial:'))



  // -------------------------------------------------------------
  // Render: Connected State
  // [ ● COM5 · 115200 · imzalı 🔒 ] [ Bağlantıyı kes ]
  // -------------------------------------------------------------
  if (status === 'connected') {
    const vehicleTooltip = vehicle
      ? `${vehicle.vehicleType} · SysID ${vehicle.systemId}`
      : t('connection.status.connected')

    // Display summary: for serial port extract port/baud, or link address
    let linkSummary = link ?? 'Bağlı'
    if (link?.startsWith('serial:')) {
      const parts = link.split(':')
      linkSummary = `${parts[1] || 'Seri'} · ${parts[2] || baud}`
    } else if (link) {
      linkSummary = link
    }

    return (
      <div
        className={cn(
          'flex items-center gap-2 select-none text-xs shrink-0 whitespace-nowrap',
          className,
        )}
        data-testid="connection-bar-connected"
      >
        <ToastContainer />
        <div
          title={vehicleTooltip}
          data-testid="connected-badge"
          className="flex items-center gap-1.5 px-2.5 py-1 rounded bg-ok-bg/30 border border-ok/40 text-fg font-medium cursor-help"
        >
          <span className="w-2 h-2 rounded-full bg-ok shrink-0" aria-hidden="true" />
          <span className="font-mono text-xs">{linkSummary}</span>
          <span className="text-fg-muted font-mono">·</span>
          <span className="flex items-center gap-1 text-[11px] font-semibold">
            {signing ? (
              <>
                <span className="text-ok">{t('connection.signed', 'imzalı')}</span>
                <Lock className="w-3 h-3 text-ok" aria-hidden="true" />
              </>
            ) : (
              <>
                <span className="text-warn">{t('connection.unsigned', 'imzasız')}</span>
                <LockOpen className="w-3 h-3 text-warn" aria-hidden="true" />
              </>
            )}
          </span>
        </div>

        <button
          type="button"
          data-testid="connection-bar-disconnect-button"
          onClick={() => disconnect()}
          className="min-h-touch px-3 py-1 rounded text-xs font-semibold bg-danger-bg text-danger hover:bg-danger/20 border border-danger/40 transition-colors cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-danger"
        >
          {t('connection.disconnect', 'Bağlantıyı kes')}
        </button>
      </div>
    )
  }

  // -------------------------------------------------------------
  // Render: Waiting for Vehicle State
  // [ Araç bekleniyor… (X sn) ] [ İptal ]
  // -------------------------------------------------------------
  if (status === 'waiting') {
    return (
      <div
        className={cn(
          'flex items-center gap-2 select-none text-xs shrink-0 whitespace-nowrap',
          className,
        )}
        data-testid="connection-bar-waiting"
      >
        <ToastContainer />
        <div className="flex items-center gap-2 px-2.5 py-1 rounded bg-warn-bg/30 border border-warn/40 text-warn font-mono font-medium">
          <Loader2 className="w-3.5 h-3.5 animate-spin shrink-0 text-warn" />
          <span>
            {t('connection.waitingWithSeconds', { seconds: waitingElapsed }) ||
              `Araç bekleniyor… (${waitingElapsed} sn)`}
          </span>
        </div>
        <button
          type="button"
          data-testid="connection-bar-cancel-button"
          onClick={() => disconnect()}
          className="min-h-touch px-3 py-1 rounded text-xs font-semibold bg-surface-2 hover:bg-border text-fg border border-border transition-colors cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
        >
          {t('connection.cancel', 'İptal')}
        </button>
      </div>
    )
  }

  // -------------------------------------------------------------
  // Render: Connection Lost State
  // [ ● Bağlantı koptu ] [ Bağlantıyı kes ]
  // -------------------------------------------------------------
  if (status === 'lost') {
    return (
      <div
        className={cn(
          'flex items-center gap-2 select-none text-xs shrink-0 whitespace-nowrap',
          className,
        )}
        data-testid="connection-bar-lost"
      >
        <ToastContainer />
        <div className="flex items-center gap-1.5 px-2.5 py-1 rounded bg-danger-bg/30 border border-danger/40 text-danger font-medium">
          <span className="w-2 h-2 rounded-full bg-danger animate-pulse shrink-0" />
          <span>{t('connection.status.lost', 'Bağlantı koptu')}</span>
        </div>
        <button
          type="button"
          data-testid="connection-bar-disconnect-button"
          onClick={() => disconnect()}
          className="min-h-touch px-3 py-1 rounded text-xs font-semibold bg-surface-2 hover:bg-border text-fg border border-border transition-colors cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
        >
          {t('connection.disconnect', 'Bağlantıyı kes')}
        </button>
      </div>
    )
  }

  // -------------------------------------------------------------
  // Render: Idle / Connecting State (Dropdowns + Bağlan button)
  // -------------------------------------------------------------
  const isConnecting = status === 'connecting'

  return (
    <div
      className={cn('flex items-center gap-1.5 select-none text-xs shrink-0 flex-nowrap', className)}
      onKeyDown={handleKeyDown}
      data-testid="connection-bar"
    >
      <ToastContainer />

      {/* 1. Port Dropdown */}
      <div className="relative shrink-0">
        <select
          data-testid="port-select"
          aria-label={t('connection.port', 'Port')}
          value={selectedPortKey}
          disabled={isConnecting}
          onFocus={refreshPorts}
          onChange={(e) => handlePortChange(e.target.value)}
          className="min-h-touch h-8 bg-surface-2 hover:bg-border text-fg border border-border rounded px-2.5 pr-7 text-xs font-medium cursor-pointer outline-none focus:ring-1 focus:ring-info appearance-none transition-colors max-w-[200px] truncate"
        >
          {/* OTOMATİK */}
          <option value="auto">
            {t('connection.auto', 'OTOMATİK')} — {t('connection.autoDesc', 'Otopilot / radyo ara')}
          </option>

          {/* Serial Ports */}
          {ports.length > 0 && (
            <optgroup label="Seri Portlar">
              {ports.map((p) => (
                <option key={p.name} value={p.name}>
                  {formatPortLabel(p)}
                </option>
              ))}
            </optgroup>
          )}

          {/* Network Options */}
          <optgroup label="Ağ Bağlantıları">
            <option value="udp">{t('connection.udpListen', 'UDP (dinle)')} — 0.0.0.0:14550</option>
            <option value="udpout">
              {t('connection.udpSend', 'UDP (gönder)')} — 192.168.4.1:14550
            </option>
            <option value="tcp">{t('connection.tcp', 'TCP')} — 127.0.0.1:5760</option>
          </optgroup>

          {/* Saved Profiles */}
          {profiles.length > 0 && (
            <optgroup label={t('connection.savedProfiles', 'Kayıtlı Profiller')}>
              {profiles.map((prof: ConnectionProfile) => (
                <option key={prof.id} value={`profile:${prof.id}`}>
                  {prof.name} ({prof.address})
                </option>
              ))}
            </optgroup>
          )}
        </select>
        <ChevronDown
          className="w-3.5 h-3.5 text-fg-muted absolute right-2 top-1/2 -translate-y-1/2 pointer-events-none"
          aria-hidden="true"
        />
      </div>

      {/* 2. Baud / Address Input */}
      {isCollapsed ? (
        /* Collapsed Mode (< 1200 px): small popover trigger button */
        <div className="relative shrink-0">
          <button
            ref={popoverTriggerRef}
            type="button"
            data-testid="connection-collapsed-config-trigger"
            onClick={togglePopover}
            disabled={isConnecting}
            title={isNetwork ? 'Ağ adresi ayarla' : 'Baud ayarla'}
            aria-label={isNetwork ? 'Ağ adresi ayarla' : 'Baud ayarla'}
            aria-expanded={popoverOpen}
            className={cn(
              'min-h-touch h-8 px-2 rounded border text-xs font-mono font-medium flex items-center gap-1 transition-colors cursor-pointer outline-none focus:ring-1 focus:ring-info',
              addressError
                ? 'border-danger text-danger bg-danger-bg/20'
                : 'bg-surface-2 hover:bg-border text-fg border-border',
            )}
          >
            {isNetwork ? (
              <span className="truncate max-w-[90px]">{networkAddress || 'Adres'}</span>
            ) : (
              <span>{baud}</span>
            )}
            <ChevronDown className="w-3 h-3 text-fg-muted shrink-0" aria-hidden="true" />
          </button>

          {/* Popover via portal */}
          {popoverOpen &&
            typeof document !== 'undefined' &&
            createPortal(
              <div
                ref={popoverRef}
                data-testid="connection-config-popover"
                style={{
                  position: 'fixed',
                  top: popoverPos.top,
                  left: popoverPos.left,
                  zIndex: 9999,
                  width: '280px',
                }}
                className="bg-surface border border-border rounded-lg shadow-xl p-3 flex flex-col gap-2.5 text-xs text-fg select-none"
              >
                {isNetwork ? (
                  <div className="flex flex-col gap-1.5">
                    <label
                      htmlFor="collapsed-address-input"
                      className="font-medium text-fg-muted text-[11px]"
                    >
                      {t('connection.linkAddress', 'Bağlantı adresi')}
                    </label>
                    <input
                      id="collapsed-address-input"
                      data-testid="address-input"
                      type="text"
                      value={networkAddress}
                      onChange={(e) => handleAddressChange(e.target.value)}
                      placeholder="IP:PORT"
                      className="h-8 bg-surface-2 border border-border rounded px-2.5 font-mono text-xs text-fg outline-none focus:ring-1 focus:ring-info"
                    />
                    {addressError && (
                      <span
                        data-testid="address-inline-error"
                        className="text-[11px] text-danger font-medium flex items-center gap-1 mt-0.5"
                      >
                        <AlertCircle className="w-3 h-3 shrink-0" />
                        {addressError}
                      </span>
                    )}
                    {selectedPortKey === 'tcp' && (
                      <div className="flex items-center gap-1.5 mt-1 flex-wrap">
                        <span className="text-[10px] text-fg-muted">Hızlı:</span>
                        <button
                          type="button"
                          onClick={() => handleAddressChange('127.0.0.1:5760')}
                          className="px-1.5 py-0.5 bg-surface-2 hover:bg-border rounded text-[10px] font-mono border border-border"
                        >
                          5760
                        </button>
                        <button
                          type="button"
                          onClick={() => handleAddressChange('127.0.0.1:5762')}
                          className="px-1.5 py-0.5 bg-surface-2 hover:bg-border rounded text-[10px] font-mono border border-border"
                        >
                          5762 (SITL)
                        </button>
                        <button
                          type="button"
                          onClick={() => handleAddressChange('192.168.4.1:5760')}
                          className="px-1.5 py-0.5 bg-surface-2 hover:bg-border rounded text-[10px] font-mono border border-border"
                        >
                          ESP (192.168.4.1)
                        </button>
                      </div>
                    )}
                  </div>
                ) : (
                  <div className="flex flex-col gap-1.5">
                    <label
                      htmlFor="collapsed-baud-select"
                      className="font-medium text-fg-muted text-[11px]"
                    >
                      {t('connection.baud', 'Baud')}
                    </label>
                    <select
                      id="collapsed-baud-select"
                      data-testid="baud-select"
                      value={baud}
                      onChange={(e) => handleBaudChange(e.target.value)}
                      className="h-8 bg-surface-2 border border-border rounded px-2 text-xs font-mono text-fg outline-none focus:ring-1 focus:ring-info"
                    >
                      {SERIAL_BAUDS.map((b) => (
                        <option key={b} value={b}>
                          {b}
                        </option>
                      ))}
                    </select>
                  </div>
                )}
                <button
                  type="button"
                  onClick={() => setPopoverOpen(false)}
                  className="mt-1 min-h-touch h-8 px-3 rounded bg-surface-2 hover:bg-border text-fg font-medium border border-border transition-colors cursor-pointer flex items-center justify-center gap-1"
                >
                  <Check className="w-3.5 h-3.5 text-ok" />
                  {t('common.done', 'Tamam')}
                </button>
              </div>,
              document.body,
            )}
        </div>
      ) : isNetwork ? (
        /* Full Layout: Address Input for UDP / TCP */
        <div className="relative shrink-0 flex items-center gap-1">
          <input
            data-testid="address-input"
            type="text"
            value={networkAddress}
            disabled={isConnecting}
            onChange={(e) => handleAddressChange(e.target.value)}
            placeholder="IP:PORT"
            aria-label={t('connection.linkAddress', 'Bağlantı adresi')}
            className={cn(
              'min-h-touch h-8 bg-surface-2 hover:bg-border focus:bg-surface text-fg border rounded px-2.5 text-xs font-mono outline-none focus:ring-1 transition-colors w-[130px] sm:w-[145px]',
              addressError
                ? 'border-danger text-danger focus:ring-danger'
                : 'border-border focus:ring-info',
            )}
          />

          {/* Quick choices for TCP */}
          {selectedPortKey === 'tcp' && (
            <div className="relative group shrink-0">
              <button
                type="button"
                title="Hızlı TCP seçenekleri"
                aria-label="Hızlı TCP seçenekleri"
                className="min-h-touch h-8 px-1.5 rounded bg-surface-2 hover:bg-border text-fg-muted hover:text-fg border border-border transition-colors cursor-pointer flex items-center justify-center"
              >
                <SlidersHorizontal className="w-3 h-3" />
              </button>
              <div className="absolute right-0 top-full mt-1 hidden group-hover:flex flex-col bg-surface border border-border rounded shadow-lg p-1 min-w-[130px] z-50 text-[11px] font-mono">
                <button
                  type="button"
                  onClick={() => handleAddressChange('127.0.0.1:5760')}
                  className="px-2 py-1 text-left hover:bg-surface-2 rounded text-fg"
                >
                  127.0.0.1:5760
                </button>
                <button
                  type="button"
                  onClick={() => handleAddressChange('127.0.0.1:5762')}
                  className="px-2 py-1 text-left hover:bg-surface-2 rounded text-fg"
                >
                  127.0.0.1:5762 (SITL)
                </button>
                <button
                  type="button"
                  onClick={() => handleAddressChange('192.168.4.1:5760')}
                  className="px-2 py-1 text-left hover:bg-surface-2 rounded text-fg"
                >
                  192.168.4.1:5760
                </button>
              </div>
            </div>
          )}

          {addressError && (
            <div
              data-testid="address-inline-error"
              className="absolute left-0 top-full mt-1 bg-surface border border-danger text-danger text-[11px] px-2 py-0.5 rounded shadow-md z-50 whitespace-nowrap flex items-center gap-1 font-medium"
            >
              <AlertCircle className="w-3 h-3 shrink-0" />
              {addressError}
            </div>
          )}
        </div>
      ) : (
        /* Full Layout: Baud Dropdown for Serial */
        <div className="relative shrink-0">
          <select
            data-testid="baud-select"
            aria-label={t('connection.baud', 'Baud')}
            value={baud}
            disabled={isConnecting}
            onChange={(e) => handleBaudChange(e.target.value)}
            className="min-h-touch h-8 bg-surface-2 hover:bg-border text-fg border border-border rounded px-2.5 pr-6 text-xs font-mono cursor-pointer outline-none focus:ring-1 focus:ring-info appearance-none transition-colors w-[86px]"
          >
            {SERIAL_BAUDS.map((b) => (
              <option key={b} value={b}>
                {b}
              </option>
            ))}
          </select>
          <ChevronDown
            className="w-3.5 h-3.5 text-fg-muted absolute right-1.5 top-1/2 -translate-y-1/2 pointer-events-none"
            aria-hidden="true"
          />
        </div>
      )}

      {/* 3. Signing Key Lock / Unlock Toggle Button (visible only if at least 1 key exists) */}
      {keys.length > 0 && (
        <button
          type="button"
          data-testid="signing-lock-toggle"
          onClick={handleToggleSigning}
          disabled={isConnecting}
          title={
            signingEnabled
              ? `${t('connection.signingActive', 'İmza aktif')} (${keys[0]?.name})`
              : t('connection.signingDisabled', 'İmza kapalı')
          }
          aria-label={
            signingEnabled
              ? `${t('connection.signingActive', 'İmza aktif')} (${keys[0]?.name})`
              : t('connection.signingDisabled', 'İmza kapalı')
          }
          className={cn(
            'min-h-touch h-8 w-8 rounded border flex items-center justify-center transition-colors cursor-pointer outline-none focus:ring-1 focus:ring-info shrink-0',
            signingEnabled
              ? 'bg-ok-bg/30 border-ok/50 text-ok hover:bg-ok-bg/50'
              : 'bg-surface-2 border-border text-fg-muted hover:text-fg hover:bg-border',
          )}
        >
          {signingEnabled ? (
            <Lock className="w-3.5 h-3.5" aria-hidden="true" />
          ) : (
            <LockOpen className="w-3.5 h-3.5" aria-hidden="true" />
          )}
        </button>
      )}

      {/* 4. Bağlan Button */}
      <button
        type="button"
        data-testid="connection-bar-connect-button"
        onClick={handleConnect}
        disabled={isConnecting}
        className="min-h-touch h-8 px-3.5 rounded text-xs font-semibold bg-info text-white hover:opacity-90 active:scale-[0.98] transition-all cursor-pointer flex items-center gap-1.5 shadow-xs disabled:opacity-60 disabled:cursor-not-allowed shrink-0 focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
      >
        {isConnecting ? (
          <>
            <Loader2 className="w-3.5 h-3.5 animate-spin shrink-0" />
            <span>{t('connection.status.connecting', 'Bağlanıyor…')}</span>
          </>
        ) : (
          <span>{t('connection.connect', 'Bağlan')}</span>
        )}
      </button>
    </div>
  )
}
