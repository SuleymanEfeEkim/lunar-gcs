import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertTriangle, X } from 'lucide-react'
import { useConnection, type SecurityAlertEntry } from '@/store/connection'

export function CriticalAlertStrip() {
  const { t } = useTranslation()
  const status = useConnection((s) => s.status)
  const lostSilentForS = useConnection((s) => s.lostSilentForS)
  const lostAt = useConnection((s) => s.lostAt)
  const alerts = useConnection((s) => s.alerts)

  const [dismissedIds, setDismissedIds] = useState<Set<number | string>>(new Set())
  // Clock for the "lost for N s" counter; updated by the interval below (not read during render).
  const [now, setNow] = useState(() => Date.now())

  const isLost = status === 'lost'
  const [prevIsLost, setPrevIsLost] = useState(isLost)

  // Reset dismissed 'lost' when recovering from lost status
  if (isLost !== prevIsLost) {
    setPrevIsLost(isLost)
    if (!isLost && dismissedIds.has('lost')) {
      setDismissedIds((prev) => {
        const next = new Set(prev)
        next.delete('lost')
        return next
      })
    }
  }

  // Periodic tick every second only while status is 'lost'
  useEffect(() => {
    if (!isLost) return
    const interval = setInterval(() => {
      setNow(Date.now())
    }, 1000)
    return () => clearInterval(interval)
  }, [isLost])

  // Derive lost seconds during render
  const elapsed = lostAt ? Math.floor((now - lostAt) / 1000) : 0
  const initial = lostSilentForS ?? 3
  const lostSeconds = Math.max(1, elapsed + initial)

  const lostKey = lostAt != null ? `lost-${lostAt}` : 'lost'

  // Determine which danger alert to show
  // 1. Connection lost
  const showLost = isLost && !dismissedIds.has(lostKey) && !dismissedIds.has('lost')

  // 2. Newest danger alert from store
  const newestDangerAlert = alerts.find((a: SecurityAlertEntry) => {
    if (dismissedIds.has(a.id)) return false
    if (a.severity === 'danger') return true
    if ('reason' in a && a.reason) return true
    if (
      'kind' in a &&
      (a.kind === 'foreignGcs' ||
        a.kind === 'foreignCommand' ||
        a.kind === 'linkDegraded' ||
        a.kind === 'radioInterference')
    ) {
      return true
    }
    return false
  })

  if (!showLost && !newestDangerAlert) {
    return null
  }

  const handleDismiss = () => {
    if (showLost) {
      setDismissedIds((prev) => new Set(prev).add(lostKey).add('lost'))
    } else if (newestDangerAlert) {
      setDismissedIds((prev) => new Set(prev).add(newestDangerAlert.id))
    }
  }

  const getAlertText = (): string => {
    if (showLost) {
      return t('alerts.connectionLost', { seconds: lostSeconds })
    }

    if (!newestDangerAlert) return ''

    if ('reason' in newestDangerAlert && newestDangerAlert.reason) {
      return t(`security.reasons.${newestDangerAlert.reason}`)
    }

    if ('kind' in newestDangerAlert && newestDangerAlert.kind) {
      switch (newestDangerAlert.kind) {
        case 'foreignGcs':
          return t('security.events.foreignGcs.title')
        case 'foreignCommand':
          return t('security.events.foreignCommand.title')
        case 'linkDegraded':
          return t('security.events.linkDegraded.title', {
            loss: newestDangerAlert.lossPercent?.toFixed(1) ?? '?',
          })
        case 'radioInterference':
          return t('security.events.radioInterference.title')
        default:
          // Health alerts carry their own Turkish text (e.g. 'Batarya kritik').
          return (
            newestDangerAlert.text ??
            t(`security.events.${newestDangerAlert.kind}.title`, { defaultValue: 'Uyarı' })
          )
      }
    }

    return 'Kritik uyarı'
  }

  return (
    <>
      <style>{`
        @keyframes criticalSlideIn {
          from {
            transform: translate(-50%, -100%);
            opacity: 0;
          }
          to {
            transform: translate(-50%, 0);
            opacity: 1;
          }
        }
      `}</style>
      <div
        role="alert"
        aria-live="assertive"
        className="fixed top-[52px] left-1/2 z-50 flex items-center gap-3 bg-danger-solid text-white px-3.5 py-1.5 rounded-ctl shadow-float font-semibold text-control max-w-[90vw] pointer-events-auto"
        style={{
          transform: 'translateX(-50%)',
          animation: 'criticalSlideIn 150ms ease-out forwards',
        }}
      >
        <AlertTriangle className="w-4 h-4 shrink-0 text-white" aria-hidden="true" />
        <span className="truncate">{getAlertText()}</span>
        <button
          type="button"
          onClick={handleDismiss}
          aria-label={t('alerts.dismiss')}
          className="flex items-center justify-center w-8 h-8 -mr-1 rounded-ctl hover:bg-white/20 active:bg-white/30 text-white transition-colors cursor-pointer min-h-touch min-w-[44px]"
        >
          <X className="w-4 h-4" aria-hidden="true" />
        </button>
      </div>
    </>
  )
}
