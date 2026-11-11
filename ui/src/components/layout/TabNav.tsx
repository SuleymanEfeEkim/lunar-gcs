import { useEffect, useRef, useState } from 'react'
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
  const [windowHeight, setWindowHeight] = useState(() =>
    typeof window !== 'undefined' ? window.innerHeight : 800,
  )

  useEffect(() => {
    const handleResize = () => setWindowHeight(window.innerHeight)
    window.addEventListener('resize', handleResize)
    return () => window.removeEventListener('resize', handleResize)
  }, [])

  const hideLabels = windowHeight < 700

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
      className="w-16 border-r border-border bg-surface shrink-0 flex flex-col py-2 select-none"
    >
      <div
        role="tablist"
        aria-orientation="vertical"
        className="flex flex-col gap-1 px-1.5"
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
              title={t(`tabs.${tab.id}`)}
              aria-label={t(`tabs.${tab.id}`)}
              onClick={() => onSelectTab(tab.id)}
              onKeyDown={(e) => handleKeyDown(e, index)}
              className={cn(
                'relative flex flex-col items-center justify-center py-1.5 px-1 rounded text-[10px] font-medium transition-colors min-h-touch w-full outline-none focus-visible:ring-2 focus-visible:ring-info',
                hideLabels ? 'h-11' : 'h-14',
                isSelected
                  ? 'bg-info-bg text-info font-semibold'
                  : 'text-fg-muted hover:text-fg hover:bg-surface-2',
              )}
            >
              {isSelected && (
                <span
                  className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r bg-info"
                  aria-hidden="true"
                />
              )}
              <Icon className="w-5 h-5 shrink-0" aria-hidden="true" />
              {!hideLabels && (
                <span className="truncate max-w-full mt-1 text-[10px] leading-tight tracking-tight">
                  {tab.id === 'params' ? t('tabs.paramsShort', 'Param.') : t(`tabs.${tab.id}`)}
                </span>
              )}
            </button>
          )
        })}
      </div>
    </nav>
  )
}
