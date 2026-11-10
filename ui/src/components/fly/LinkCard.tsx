import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { formatPercent, formatRateKb } from './format'
import { cn } from '@/lib/utils'

export interface LinkCardProps {
  hideTitle?: boolean
  framed?: boolean
}

export function LinkCard({ hideTitle, framed }: LinkCardProps = {}) {
  const { t } = useTranslation()
  const signing = useConnection((s) => s.signing)
  const keyFingerprint = useConnection((s) => s.keyFingerprint)
  const heartbeatSignature = useConnection((s) => s.telemetry?.heartbeatSignature ?? null)
  const stats = useConnection((s) => s.stats)

  const renderHeartbeatSig = () => {
    switch (heartbeatSignature) {
      case 'verified':
        return (
          <span className="px-2 py-0.5 rounded text-xs font-semibold bg-ok-bg text-ok">
            {t('link.signature.verified')}
          </span>
        )
      case 'unverified':
        return (
          <span className="px-2 py-0.5 rounded text-xs font-semibold bg-warn-bg text-warn">
            {t('link.signature.unverified')}
          </span>
        )
      case 'none':
        return (
          <span className="px-2 py-0.5 rounded text-xs font-semibold bg-surface-2 text-fg-muted">
            {t('link.signature.none')}
          </span>
        )
      default:
        return (
          <span className="font-mono text-fg-muted" aria-label={t('common.noData')}>
            —
          </span>
        )
    }
  }

  const rejectedTotal = stats
    ? stats.rejectedUnsigned + stats.rejectedBadSignature + stats.rejectedMavlink1
    : null

  return (
    <div
      className={cn(
        'flex flex-col gap-4 text-fg h-full w-full overflow-auto',
        framed ? 'p-3 bg-transparent' : 'bg-surface border border-border rounded-lg p-5 shadow-xs',
      )}
    >
      {!framed && !hideTitle && (
        <h2 className="text-base font-semibold tracking-tight text-fg shrink-0">{t('link.title')}</h2>
      )}

      <div className="flex flex-col gap-2 p-3 bg-surface-2/40 rounded border border-border/50">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs text-fg-muted font-medium">{t('link.signing.title')}</span>
          {signing ? (
            <span className="px-2.5 py-0.5 rounded text-xs font-semibold bg-ok-bg text-ok">
              {t('link.signing.signed', { fingerprint: keyFingerprint ?? '' })}
            </span>
          ) : (
            <span className="px-2.5 py-0.5 rounded text-xs font-semibold bg-warn-bg text-warn">
              {t('link.signing.unsigned')}
            </span>
          )}
        </div>
        {!signing && (
          <p className="text-xs text-fg-muted leading-tight">{t('link.signing.unsignedHint')}</p>
        )}
      </div>

      <div className="flex items-center justify-between p-3 bg-surface-2/40 rounded border border-border/50">
        <span className="text-xs text-fg-muted font-medium">{t('link.signature.title')}</span>
        <div>{renderHeartbeatSig()}</div>
      </div>

      <div className="flex flex-col gap-2">
        <h3 className="text-xs font-semibold uppercase tracking-wider text-fg-muted">
          {t('link.stats.title')}
        </h3>

        <div className="grid grid-cols-2 sm:grid-cols-3 gap-2.5">
          <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
            <span className="text-[11px] text-fg-muted font-medium">{t('link.stats.received')}</span>
            <span className="text-sm font-mono font-semibold tabular-nums text-fg mt-1">
              {stats ? (
                stats.rxPackets
              ) : (
                <span className="text-fg-muted font-normal" aria-label={t('common.noData')}>
                  —
                </span>
              )}
            </span>
          </div>

          <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
            <span className="text-[11px] text-fg-muted font-medium">{t('link.stats.sent')}</span>
            <span className="text-sm font-mono font-semibold tabular-nums text-fg mt-1">
              {stats ? (
                stats.txPackets
              ) : (
                <span className="text-fg-muted font-normal" aria-label={t('common.noData')}>
                  —
                </span>
              )}
            </span>
          </div>

          <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
            <span className="text-[11px] text-fg-muted font-medium">{t('link.stats.lost')}</span>
            <span className="text-sm font-mono font-semibold tabular-nums text-fg mt-1">
              {stats ? (
                stats.lostPackets
              ) : (
                <span className="text-fg-muted font-normal" aria-label={t('common.noData')}>
                  —
                </span>
              )}
            </span>
          </div>

          <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
            <span className="text-[11px] text-fg-muted font-medium">{t('link.stats.loss')}</span>
            <span className="text-sm font-mono font-semibold tabular-nums text-fg mt-1">
              {stats ? (
                formatPercent(stats.lossPercent, 1)
              ) : (
                <span className="text-fg-muted font-normal" aria-label={t('common.noData')}>
                  —
                </span>
              )}
            </span>
          </div>

          <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
            <span className="text-[11px] text-fg-muted font-medium">{t('link.stats.rate')}</span>
            <span className="text-sm font-mono font-semibold tabular-nums text-fg mt-1">
              {stats ? (
                formatRateKb(stats.rxBytesPerSec)
              ) : (
                <span className="text-fg-muted font-normal" aria-label={t('common.noData')}>
                  —
                </span>
              )}
            </span>
          </div>

          <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
            <span className="text-[11px] text-fg-muted font-medium">{t('link.stats.rejected')}</span>
            <span
              className={cn(
                'text-sm font-mono font-semibold tabular-nums mt-1',
                rejectedTotal !== null && rejectedTotal > 0 ? 'text-danger font-bold' : 'text-fg',
              )}
            >
              {rejectedTotal !== null ? (
                rejectedTotal
              ) : (
                <span className="text-fg-muted font-normal" aria-label={t('common.noData')}>
                  —
                </span>
              )}
            </span>
          </div>
        </div>
      </div>
    </div>
  )
}
