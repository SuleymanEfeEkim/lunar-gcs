import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { useVehicleHealth } from '@/hooks/useVehicleHealth'
import { TelemetryRow } from '@/components/ui/TelemetryRow'
import { cn } from '@/lib/utils'

export interface LinkCardProps {
  hideTitle?: boolean
  framed?: boolean
}

export function LinkCard({ hideTitle, framed }: LinkCardProps = {}) {
  const { t } = useTranslation()
  const stats = useConnection((s) => s.stats)
  const signing = useConnection((s) => s.signing)
  const linkOpen = useConnection((s) => s.status !== 'idle' && s.status !== 'connecting')
  const keyFingerprint = useConnection((s) => s.keyFingerprint)
  const health = useVehicleHealth()

  const rejectedCount = stats
    ? stats.rejectedUnsigned + stats.rejectedBadSignature + stats.rejectedMavlink1
    : null

  const rejectedBreakdown = stats
    ? `${stats.rejectedUnsigned} / ${stats.rejectedBadSignature} / ${stats.rejectedMavlink1}`
    : null

  const rejectedLevel = rejectedCount != null && rejectedCount > 0 ? 'warn' : 'ok'

  return (
    <div
      className={cn(
        'w-full h-full flex flex-col text-fg overflow-y-auto',
        framed
          ? 'bg-transparent p-0'
          : 'bg-surface border border-border rounded-ctl shadow-float p-2',
      )}
    >
      {!framed && !hideTitle && (
        <div className="px-3 py-1.5 border-b border-border text-label label-caps text-fg-muted font-semibold shrink-0">
          {t('link.title', 'Link')}
        </div>
      )}

      <div className="flex flex-col flex-1 divide-y divide-border">
        {/* Signing State */}
        <div className="relative flex items-center justify-between gap-3 h-7 pl-3 pr-2">
          <span className="text-meta text-fg-muted">
            {t('link.signing.title', 'İmzalama durumu')}
          </span>
          {!linkOpen ? (
            <span className="text-value text-fg-muted" data-testid="link-signing-badge">—</span>
          ) : signing ? (
            <span
              className="inline-flex items-center gap-1.5 px-1.5 h-5 rounded-badge font-semibold text-meta whitespace-nowrap bg-ok-bg text-ok"
              data-testid="link-signing-badge"
            >
              <span className="w-1.5 h-1.5 rounded-full bg-current shrink-0" aria-hidden="true" />
              {t('link.signing.signed', { fingerprint: keyFingerprint ? keyFingerprint.slice(0, 8) : '—' })}
            </span>
          ) : (
            <span
              className="inline-flex items-center gap-1.5 px-1.5 h-5 rounded-badge font-semibold text-meta whitespace-nowrap bg-warn-bg text-warn"
              data-testid="link-signing-badge"
            >
              <span className="w-1.5 h-1.5 rounded-full bg-current shrink-0" aria-hidden="true" />
              {t('link.signing.unsigned', 'İmzasız bağlantı')}
            </span>
          )}
        </div>

        {/* Stats */}
        <TelemetryRow
          label={t('link.stats.received', 'Alınan paket')}
          value={stats?.rxPackets != null ? stats.rxPackets : null}
          data-testid="link-rx-packets"
        />

        <TelemetryRow
          label={t('link.stats.lost', 'Kayıp paket')}
          value={stats?.lostPackets != null ? stats.lostPackets : null}
          level="ok" /* cumulative counter: colour comes from the loss % row */
          data-testid="link-lost-packets"
        />

        <TelemetryRow
          label={t('link.stats.loss', 'Kayıp %')}
          value={stats?.lossPercent != null ? stats.lossPercent.toFixed(1) : null}
          unit="%"
          level={health.link}
          data-testid="link-loss-percent"
        />

        <TelemetryRow
          label={t('link.stats.rate', 'Gelen kB/s')}
          value={stats?.rxBytesPerSec != null ? (stats.rxBytesPerSec / 1024).toFixed(1) : null}
          unit="kB/s"
          data-testid="link-rate"
        />

        <TelemetryRow
          label={t('link.stats.rejectedDetailed', 'Reddedilen (imzasız/hatalı/v1)')}
          value={rejectedBreakdown}
          hint={t('link.stats.rejectedHint', 'İmzasız / Hatalı imza / MAVLink1')}
          level={rejectedLevel}
          data-testid="link-rejected"
        />
      </div>
    </div>
  )
}
