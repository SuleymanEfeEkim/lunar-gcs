import { ErrorBoundary } from './ErrorBoundary'
import { useEffect, useState } from 'react'
import { TopBar } from './TopBar'
import { HealthMonitor } from './HealthMonitor'
import { TabNav, type TabId } from './TabNav'
import { FlyPage } from '@/pages/FlyPage'
import { PlanPage } from '@/pages/PlanPage'
import { SetupPage } from '@/pages/SetupPage'
import { ParamsPage } from '@/pages/ParamsPage'
import { AnalyzePage } from '@/pages/AnalyzePage'
import { PluginsPage } from '@/pages/PluginsPage'
import { SettingsPage } from '@/pages/SettingsPage'
import { cn } from '@/lib/utils'

export function AppShell() {
  const [activeTab, setActiveTab] = useState<TabId>('fly')

  useEffect(() => {
    const handleNavigate = (e: Event) => {
      const custom = e as CustomEvent<TabId>
      if (custom.detail) {
        setActiveTab(custom.detail)
      }
    }
    window.addEventListener('navigate-tab', handleNavigate)
    return () => window.removeEventListener('navigate-tab', handleNavigate)
  }, [])

  const renderPage = (tab: TabId) => {
    switch (tab) {
      case 'fly':
        return <FlyPage />
      case 'plan':
        return <PlanPage />
      case 'setup':
        return <SetupPage />
      case 'params':
        return <ParamsPage />
      case 'analyze':
        return <AnalyzePage />
      case 'plugins':
        return <PluginsPage />
      case 'settings':
        return <SettingsPage />
    }
  }

  return (
    <div className="flex flex-col h-screen w-screen overflow-hidden bg-bg text-fg">
      <HealthMonitor />
      <TopBar activeTab={activeTab} />
      <div className="flex flex-1 min-w-0 min-h-0 overflow-hidden">
        <TabNav activeTab={activeTab} onSelectTab={setActiveTab} />
        <main
          role="tabpanel"
          id={`tabpanel-${activeTab}`}
          aria-labelledby={`tab-${activeTab}`}
          className={cn(
            'flex-1 min-w-0 min-h-0 h-full',
            activeTab === 'fly' ? 'relative overflow-hidden p-0' : 'overflow-y-auto p-6',
          )}
        >
          <ErrorBoundary key={activeTab} name="Sayfa">{renderPage(activeTab)}</ErrorBoundary>
        </main>
      </div>
    </div>
  )
}
