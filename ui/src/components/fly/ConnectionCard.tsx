import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { ConnectionBar } from '@/components/connection/ConnectionBar'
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

  const statusInfo = getConnectionStatusInfo(status, t)
  const isConnected = status === 'connected'

  return (
    <div
      className={cn(
        'flex flex-col gap-4 text-fg h-full w-full overflow-auto',
        framed ? 'p-3 bg-transparent' : 'bg-surface border border-border rounded-ctl p-4 shadow-float',
      )}
    >
      <div className="flex items-center justify-between gap-4 shrink-0">
        {!framed && !hideTitle && (
          <h2 className="text-base font-semibold tracking-tight text-fg">{t('connection.title')}</h2>
        )}
        <div className="flex items-center gap-2">
          <span className="text-xs text-fg-muted font-medium">{t('connection.statusLabel')}:</span>
          <span
            className={cn('px-2.5 py-0.5 rounded-badge text-meta font-semibold select-none', statusInfo.color)}
          >
            ● {statusInfo.text}
          </span>
        </div>
      </div>

      {isConnected && vehicle && (
        <div className="text-meta text-fg-muted font-mono bg-surface-2 px-3 py-1.5 rounded-ctl border border-border">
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
          className="bg-danger-bg border border-danger/40 text-danger rounded-ctl p-3 text-meta flex flex-col gap-1"
        >
          <div className="font-semibold">{error.messageTr}</div>
          {error.detail && (
            <div className="font-mono text-[11px] opacity-90 break-all">{error.detail}</div>
          )}
        </div>
      )}

      <div className="p-3 bg-surface-2 rounded-ctl border border-border flex flex-col gap-2">
        {/* Inside a card the bar wraps onto several lines instead of overflowing sideways. */}
        <ConnectionBar className="flex-wrap shrink w-full min-w-0" />
      </div>
    </div>
  )
}
