import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { listSigningKeys, type KeyInfo } from '@/lib/telemetry'
import { useConnection } from '@/store/connection'
import { getConnectionStatusInfo } from './format'
import { cn } from '@/lib/utils'

export interface ConnectionCardProps {
  hideTitle?: boolean
  framed?: boolean
}

export function ConnectionCard({ hideTitle, framed }: ConnectionCardProps = {}) {
  const { t } = useTranslation()
  const status = useConnection((s) => s.status)
  const vehicle = useConnection((s) => s.vehicle)
  const error = useConnection((s) => s.error)
  const connect = useConnection((s) => s.connect)
  const disconnect = useConnection((s) => s.disconnect)

  const [linkAddress, setLinkAddress] = useState('udp:0.0.0.0:14550')
  const [selectedKey, setSelectedKey] = useState('')
  const [keys, setKeys] = useState<KeyInfo[]>([])
  const [cardWidth, setCardWidth] = useState<number>(600)
  const cardRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => {
    if (!cardRef.current) return
    if (typeof ResizeObserver !== 'undefined') {
      const ro = new ResizeObserver((entries) => {
        for (const entry of entries) {
          if (entry.contentRect.width > 0) {
            setCardWidth(entry.contentRect.width)
          }
        }
      })
      ro.observe(cardRef.current)
      return () => ro.disconnect()
    }
  }, [])

  useEffect(() => {
    let active = true
    listSigningKeys()
      .then((res) => {
        if (active) setKeys(res)
      })
      .catch(() => {})
    return () => {
      active = false
    }
  }, [])

  const handleConnect = async () => {
    await connect(linkAddress.trim(), selectedKey ? selectedKey : null)
  }

  const handleDisconnect = async () => {
    await disconnect()
  }

  const statusInfo = getConnectionStatusInfo(status, t)
  const isConnecting = status === 'connecting'
  const isIdle = status === 'idle'
  const isConnected = status === 'connected'
  const stackButtons = cardWidth < 520

  return (
    <div
      ref={cardRef}
      className={cn(
        '@container flex flex-col gap-4 text-fg h-full w-full overflow-auto',
        framed ? 'p-3 bg-transparent' : 'bg-surface border border-border rounded-lg p-5 shadow-xs',
      )}
    >
      <div className="flex items-center justify-between gap-4 shrink-0">
        {!framed && !hideTitle && (
          <h2 className="text-base font-semibold tracking-tight text-fg">{t('connection.title')}</h2>
        )}
        <div className="flex items-center gap-2">
          <span className="text-xs text-fg-muted font-medium">{t('connection.statusLabel')}:</span>
          <span
            className={cn('px-2.5 py-0.5 rounded text-xs font-semibold select-none', statusInfo.color)}
          >
            ● {statusInfo.text}
          </span>
        </div>
      </div>

      {isConnected && vehicle && (
        <div className="text-xs text-fg-muted font-mono bg-surface-2/60 px-3 py-1.5 rounded border border-border/50">
          {t('connection.vehicle', {
            systemId: vehicle.systemId,
            vehicleType: vehicle.vehicleType,
            autopilot: vehicle.autopilot,
          })}
        </div>
      )}

      {error && (
        <div
          role="alert"
          className="bg-danger-bg border border-danger/40 text-danger rounded-md p-3 text-xs flex flex-col gap-1"
        >
          <div className="font-semibold">{error.messageTr}</div>
          {error.detail && (
            <div className="font-mono text-[11px] opacity-90 break-all">{error.detail}</div>
          )}
        </div>
      )}

      <div className="flex flex-col gap-1.5 w-full">
        <label htmlFor="link-address-input" className="text-xs font-medium text-fg-muted">
          {t('connection.linkAddress')}
        </label>
        <input
          id="link-address-input"
          type="text"
          value={linkAddress}
          onChange={(e) => setLinkAddress(e.target.value)}
          disabled={!isIdle}
          placeholder={t('connection.linkAddressPlaceholder')}
          className="w-full bg-surface border border-border rounded px-3 py-2 text-sm font-mono text-fg min-h-touch focus:outline-none focus:ring-2 focus:ring-info disabled:opacity-50 disabled:bg-surface-2"
        />
        <p className="text-[11px] text-fg-muted leading-tight">{t('connection.formatsHelp')}</p>
      </div>

      <div className={cn('flex items-center gap-2 w-full', stackButtons ? 'flex-col' : 'flex-row')}>
        <button
          type="button"
          onClick={() => setLinkAddress('udp:0.0.0.0:14550')}
          disabled={!isIdle}
          className="w-full flex-1 min-h-touch px-3 py-1.5 rounded text-xs font-medium bg-surface-2 hover:bg-border text-fg border border-border transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
        >
          {t('connection.quickPickSitlUdp')}
        </button>
        <button
          type="button"
          onClick={() => setLinkAddress('tcp:127.0.0.1:5762')}
          disabled={!isIdle}
          className="w-full flex-1 min-h-touch px-3 py-1.5 rounded text-xs font-medium bg-surface-2 hover:bg-border text-fg border border-border transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
        >
          {t('connection.quickPickSitlTcp')}
        </button>
      </div>

      <div className="flex flex-col gap-1.5 w-full">
        <label htmlFor="signing-key-select" className="text-xs font-medium text-fg-muted">
          {t('connection.signingKey')}
        </label>
        <select
          id="signing-key-select"
          value={selectedKey}
          onChange={(e) => setSelectedKey(e.target.value)}
          disabled={!isIdle}
          className="w-full bg-surface border border-border rounded px-3 py-2 text-sm text-fg min-h-touch focus:outline-none focus:ring-2 focus:ring-info disabled:opacity-50 disabled:bg-surface-2"
        >
          <option value="">{t('connection.unsignedNoKey')}</option>
          {keys.map((k) => (
            <option key={k.name} value={k.name}>
              {k.name} ({k.fingerprint})
            </option>
          ))}
        </select>
      </div>

      <div>
        {isIdle ? (
          <button
            type="button"
            onClick={handleConnect}
            disabled={isConnecting}
            className="w-full min-h-touch px-4 py-2 rounded text-sm font-semibold bg-info text-surface hover:opacity-90 transition-opacity disabled:opacity-50 disabled:cursor-not-allowed focus-visible:ring-2 focus-visible:ring-info"
          >
            {t('connection.connect')}
          </button>
        ) : (
          <button
            type="button"
            onClick={handleDisconnect}
            disabled={isConnecting}
            className="w-full min-h-touch px-4 py-2 rounded text-sm font-semibold bg-surface-2 hover:bg-border text-fg border border-border transition-colors disabled:opacity-50 disabled:cursor-not-allowed focus-visible:ring-2 focus-visible:ring-info"
          >
            {t('connection.disconnect')}
          </button>
        )}
      </div>
    </div>
  )
}
