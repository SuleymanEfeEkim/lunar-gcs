import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { FlyMap } from '@/components/map/FlyMap'
import { Pfd } from '@/components/pfd/Pfd'
import { CriticalAlertStrip } from '@/components/fly/CriticalAlertStrip'
import { ConnectionCard } from '@/components/fly/ConnectionCard'
import { LinkCard } from '@/components/fly/LinkCard'
import { TelemetryCard } from '@/components/fly/TelemetryCard'
import { SecurityAlerts } from '@/components/fly/SecurityAlerts'
import { StatusTextLog } from '@/components/fly/StatusTextLog'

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
        <FlyMap />
      </div>

      {/* Critical Alert Strip (Centred under top bar) */}
      <CriticalAlertStrip />

      {/* Primary Flight Display (PFD) — Bottom-Left */}
      <div className="absolute bottom-5 left-5 z-30">
        <Pfd />
      </div>

      {/* When idle: ConnectionCard centred in the map area as a larger card */}
      {isIdle && (
        <div className="absolute inset-0 z-30 flex items-center justify-center p-4 pointer-events-none">
          <div className="w-full max-w-lg pointer-events-auto bg-surface/95 backdrop-blur-md rounded-xl shadow-xl border border-border p-2 [&>div]:bg-transparent [&>div]:border-0 [&>div]:shadow-none">
            <ConnectionCard />
          </div>
        </div>
      )}

      {/* When connected / active: Existing cards in a scrollable right column (~380 px, gap 12 px) */}
      {!isIdle && (
        <aside
          aria-label="Uçuş panelleri"
          className="absolute top-3 right-3 bottom-3 w-[380px] max-w-[calc(100%-80px)] z-30 flex flex-col gap-3 overflow-y-auto pointer-events-auto pr-1"
        >
          <div className="bg-surface/90 backdrop-blur-md rounded-lg border border-border shadow-md [&>div]:bg-transparent [&>div]:border-0 [&>div]:shadow-none">
            <ConnectionCard />
          </div>
          <div className="bg-surface/90 backdrop-blur-md rounded-lg border border-border shadow-md [&>div]:bg-transparent [&>div]:border-0 [&>div]:shadow-none">
            <TelemetryCard />
          </div>
          <div className="bg-surface/90 backdrop-blur-md rounded-lg border border-border shadow-md [&>div]:bg-transparent [&>div]:border-0 [&>div]:shadow-none">
            <LinkCard />
          </div>
          <div className="bg-surface/90 backdrop-blur-md rounded-lg border border-border shadow-md [&>div]:bg-transparent [&>div]:border-0 [&>div]:shadow-none">
            <SecurityAlerts />
          </div>
          <div className="bg-surface/90 backdrop-blur-md rounded-lg border border-border shadow-md [&>div]:bg-transparent [&>div]:border-0 [&>div]:shadow-none">
            <StatusTextLog />
          </div>
        </aside>
      )}
    </div>
  )
}
