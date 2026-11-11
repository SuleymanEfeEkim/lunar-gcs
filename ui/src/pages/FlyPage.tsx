import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { FlyMap } from '@/components/map/FlyMap'
import { CriticalAlertStrip } from '@/components/fly/CriticalAlertStrip'
import { WidgetLayer } from '@/components/widgets/WidgetLayer'
import { FlyTools } from '@/components/fly/FlyTools'
import { InstrumentPanel } from '@/components/fly/InstrumentPanel'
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

      {/* Left vertical action strip ("fly tools", modern QGC layout) */}
      <div className="absolute top-3 left-3 z-30 pointer-events-auto">
        <ErrorBoundary name="Uçuş araçları">
          <FlyTools />
        </ErrorBoundary>
      </div>

      {/* Bottom-right Instrument panel (single block, modern QGC layout) */}
      <div className="absolute bottom-3 right-3 z-30 pointer-events-auto">
        <ErrorBoundary name="Gösterge paneli">
          <InstrumentPanel />
        </ErrorBoundary>
      </div>

      {/* Free-floating Widget Layer */}
      <ErrorBoundary name="Widget katmanı"><WidgetLayer /></ErrorBoundary>
    </div>
  )
}
