import { useTranslation } from 'react-i18next'
import { ConnectionCard } from '@/components/fly/ConnectionCard'
import { LinkCard } from '@/components/fly/LinkCard'
import { TelemetryCard } from '@/components/fly/TelemetryCard'
import { SecurityAlerts } from '@/components/fly/SecurityAlerts'
import { StatusTextLog } from '@/components/fly/StatusTextLog'

export function FlyPage() {
  const { t } = useTranslation()

  return (
    <div className="space-y-6">
      <h1 className="text-2xl font-bold tracking-tight text-fg">{t('pages.fly.title')}</h1>

      <div className="grid grid-cols-1 min-[1100px]:grid-cols-2 gap-6 items-start">
        <div className="flex flex-col gap-6 min-w-0">
          <ConnectionCard />
          <LinkCard />
        </div>
        <div className="flex flex-col gap-6 min-w-0">
          <TelemetryCard />
          <SecurityAlerts />
          <StatusTextLog />
        </div>
      </div>
    </div>
  )
}
