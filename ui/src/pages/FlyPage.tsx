import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { FlyMap } from '@/components/map/FlyMap'
import { Pfd } from '@/components/pfd/Pfd'
import { CriticalAlertStrip } from '@/components/fly/CriticalAlertStrip'
import { ConnectionCard } from '@/components/fly/ConnectionCard'
import { WidgetLayer } from '@/components/widgets/WidgetLayer'
import { ActionBar } from '@/components/fly/ActionBar'
import { ErrorBoundary } from '@/components/layout/ErrorBoundary'

export function FlyPage() {
  const { t } = useTranslation()
  const status = useConnection((s) => s.status)
  const isIdle = status === 'idle'

  return (
    <div className="relative w-full h-full overflow-hidden">
      {/* Accessible page title for screen readers and tests */}
      <h1 className="sr-only">{t('pages.fly.title')}</h1>

      {/* Real Full-bleed Background Map */}
      <div className="absolute inset-0 z-0">
        <ErrorBoundary name="Harita"><FlyMap /></ErrorBoundary>
      </div>

      {/* Critical Alert Strip (Centred under top bar) */}
      <ErrorBoundary name="UyarÄ± Åeridi" silent><CriticalAlertStrip /></ErrorBoundary>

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
      <ErrorBoundary name="Widget katmanÄ±"><WidgetLayer /></ErrorBoundary>

      {/* When idle: ConnectionCard centred in the map area as a larger card */}
      {isIdle && (
        <div className="absolute inset-0 z-30 flex items-center justify-center p-4 pointer-events-none">
          <div
            className="w-full max-h-[calc(100%-2rem)] overflow-auto pointer-events-auto bg-surface/95 backdrop-blur-md rounded-xl shadow-xl border border-border p-2 [&>div]:bg-transparent [&>div]:border-0 [&>div]:shadow-none"
            style={{ width: 'min(480px, calc(100% - 2rem))' }}
          >
            <ConnectionCard />
          </div>
        </div>
      )}
    </div>
  )
}
