import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { FlyMap } from '@/components/map/FlyMap'
import { Pfd } from '@/components/pfd/Pfd'
import { CriticalAlertStrip } from '@/components/fly/CriticalAlertStrip'
import { WidgetLayer } from '@/components/widgets/WidgetLayer'
import { ActionBar } from '@/components/fly/ActionBar'
import { ErrorBoundary } from '@/components/layout/ErrorBoundary'
import { cn } from '@/lib/utils'

export function FlyPage() {
  const { t } = useTranslation()
  const status = useConnection((s) => s.status)
  const isLost = status === 'lost'
  const isWaiting = status === 'waiting'

  return (
    <div className="relative w-full h-full overflow-hidden">
      {/* Accessible page title for screen readers and tests */}
      <h1 className="sr-only">{t('pages.fly.title')}</h1>

      {/* Real Full-bleed Background Map (dims slightly when link is lost) */}
      <div className={cn('absolute inset-0 z-0 transition-opacity duration-300', isLost && 'opacity-75')}>
        <ErrorBoundary name="Harita"><FlyMap /></ErrorBoundary>
      </div>

      {/* Critical Alert Strip (Centred under top bar) */}
      <ErrorBoundary name="Uyarı şeridi" silent><CriticalAlertStrip /></ErrorBoundary>

      {/* Top Floating State: Waiting for vehicle */}
      {isWaiting && (
        <div className="absolute top-3 left-1/2 -translate-x-1/2 z-30 pointer-events-none select-none">
          <div className="px-3 py-1 rounded-badge bg-surface border border-border shadow-float text-fg text-meta font-medium flex items-center gap-2 pointer-events-auto">
            <span className="w-2 h-2 rounded-full bg-warn shrink-0" aria-hidden="true" />
            <span>{t('connection.waitingVehicle', 'Araç bekleniyor…')}</span>
          </div>
        </div>
      )}

      {/* Bottom row: PFD (left) + action bar centred in the space left of the widget column.
          One flex row so the bar can never slide under the PFD or the column, whatever the
          PFD (compact/full) width or window size. Right inset = widget column width (same
          formula as store/layout.ts) + gaps. */}
      <div
        className="absolute bottom-5 left-5 z-40 flex items-end gap-3 pointer-events-none"
        style={{ right: 'calc(clamp(280px, 26vw, 380px) + 28px)' }}
      >
        <div className="shrink-0 pointer-events-auto">
          <ErrorBoundary name="PFD"><Pfd /></ErrorBoundary>
        </div>
        <div className="flex-1 min-w-0 flex justify-center">
          <div className="max-w-full overflow-x-auto pointer-events-auto">
            <ErrorBoundary name="Eylem çubuğu"><ActionBar /></ErrorBoundary>
          </div>
        </div>
      </div>

      {/* Free-floating Widget Layer */}
      <ErrorBoundary name="Widget katmanı"><WidgetLayer /></ErrorBoundary>
    </div>
  )
}
