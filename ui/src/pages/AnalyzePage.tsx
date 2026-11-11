import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Activity, LineChart, FileDown } from 'lucide-react'
import { MavlinkInspector } from '@/components/analyze/MavlinkInspector'
import { LivePlot } from '@/components/analyze/LivePlot'
import { LogDownload } from '@/components/analyze/LogDownload'
import { cn } from '@/lib/utils'

type AnalyzeTab = 'inspector' | 'plot' | 'logs'

export function AnalyzePage() {
  const { t } = useTranslation()
  const [activeTab, setActiveTab] = useState<AnalyzeTab>('inspector')

  const tabs: { id: AnalyzeTab; label: string; icon: typeof Activity }[] = [
    { id: 'inspector', label: t('analyze.tabs.inspector'), icon: Activity },
    { id: 'plot', label: t('analyze.tabs.plot'), icon: LineChart },
    { id: 'logs', label: t('analyze.tabs.logs'), icon: FileDown },
  ]

  return (
    <div className="h-full min-h-0 w-full flex flex-col overflow-hidden bg-bg p-4 sm:p-6">
      {/* Top Header & Tab Navigation */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-4 border-b border-border shrink-0">
        <div>
          <h1 className="text-xl sm:text-2xl font-bold tracking-tight text-fg">
            {t('analyze.title')}
          </h1>
        </div>

        {/* Tab buttons */}
        <div className="flex items-center gap-1.5 bg-surface border border-border p-1 rounded-xl shadow-xs overflow-x-auto">
          {tabs.map((tab) => {
            const Icon = tab.icon
            const isActive = activeTab === tab.id
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setActiveTab(tab.id)}
                className={cn(
                  'min-h-[44px] px-3.5 py-2 rounded-lg text-xs font-semibold flex items-center gap-2 transition-all cursor-pointer whitespace-nowrap select-none',
                  isActive
                    ? 'bg-primary text-primary-fg shadow-xs'
                    : 'text-fg-muted hover:text-fg hover:bg-surface-2',
                )}
              >
                <Icon className="w-4 h-4 shrink-0" />
                <span>{tab.label}</span>
              </button>
            )
          })}
        </div>
      </div>

      {/* Tab Content */}
      <div className="flex-1 min-h-0 pt-4 overflow-hidden">
        {activeTab === 'inspector' && <MavlinkInspector />}
        {activeTab === 'plot' && <LivePlot />}
        {activeTab === 'logs' && <LogDownload />}
      </div>
    </div>
  )
}
