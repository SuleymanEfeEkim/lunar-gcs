import { useRef } from 'react'
import { useTranslation } from 'react-i18next'
import {
  Activity,
  Map,
  Plane,
  Puzzle,
  Settings,
  SlidersHorizontal,
  Wrench,
  type LucideIcon,
} from 'lucide-react'
import { cn } from '@/lib/utils'

export type TabId = 'fly' | 'plan' | 'setup' | 'params' | 'analyze' | 'plugins' | 'settings'

export interface TabDefinition {
  id: TabId
  icon: LucideIcon
}

const TABS: readonly TabDefinition[] = [
  { id: 'fly', icon: Plane },
  { id: 'plan', icon: Map },
  { id: 'setup', icon: Wrench },
  { id: 'params', icon: SlidersHorizontal },
  { id: 'analyze', icon: Activity },
  { id: 'plugins', icon: Puzzle },
  { id: 'settings', icon: Settings },
] as const

export interface TabNavProps {
  activeTab: TabId
  onSelectTab: (tab: TabId) => void
}

export function TabNav({ activeTab, onSelectTab }: TabNavProps) {
  const { t } = useTranslation()
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([])

  const handleKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>, currentIndex: number) => {
    let targetIndex = currentIndex

    if (e.key === 'ArrowDown') {
      e.preventDefault()
      targetIndex = (currentIndex + 1) % TABS.length
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      targetIndex = (currentIndex - 1 + TABS.length) % TABS.length
    } else if (e.key === 'Home') {
      e.preventDefault()
      targetIndex = 0
    } else if (e.key === 'End') {
      e.preventDefault()
      targetIndex = TABS.length - 1
    } else {
      return
    }

    const targetTab = TABS[targetIndex]
    onSelectTab(targetTab.id)
    tabRefs.current[targetIndex]?.focus()
  }

  return (
    <nav
      aria-label={t('tabs.navLabel')}
      className="w-56 border-r border-border bg-surface shrink-0 flex flex-col py-2 select-none"
    >
      <div
        role="tablist"
        aria-orientation="vertical"
        className="flex flex-col gap-1 px-2"
      >
        {TABS.map((tab, index) => {
          const isSelected = activeTab === tab.id
          const Icon = tab.icon

          return (
            <button
              key={tab.id}
              ref={(el) => {
                tabRefs.current[index] = el
              }}
              role="tab"
              id={`tab-${tab.id}`}
              aria-selected={isSelected}
              aria-controls={`tabpanel-${tab.id}`}
              tabIndex={isSelected ? 0 : -1}
              onClick={() => onSelectTab(tab.id)}
              onKeyDown={(e) => handleKeyDown(e, index)}
              className={cn(
                'flex items-center gap-3 px-3 rounded border-l-4 text-sm font-medium transition-colors text-left min-h-touch outline-none focus-visible:ring-2 focus-visible:ring-info',
                isSelected
                  ? 'bg-info-bg text-info border-info font-semibold'
                  : 'border-transparent text-fg-muted hover:text-fg hover:bg-surface-2',
              )}
            >
              <Icon className="w-5 h-5 shrink-0" aria-hidden="true" />
              <span className="truncate">{t(`tabs.${tab.id}`)}</span>
            </button>
          )
        })}
      </div>
    </nav>
  )
}
