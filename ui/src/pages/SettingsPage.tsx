import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  Sliders,
  Radio,
  KeyRound,
  Map as MapIcon,
  Code2,
  Info,
} from 'lucide-react'
import { GeneralSettings } from '@/components/settings/GeneralSettings'
import { ProfileSettings } from '@/components/settings/ProfileSettings'
import { SigningKeySettings } from '@/components/settings/SigningKeySettings'
import { MapSettings } from '@/components/settings/MapSettings'
import { DeveloperSettings } from '@/components/settings/DeveloperSettings'
import { AboutSettings } from '@/components/settings/AboutSettings'
import { cn } from '@/lib/utils'

type SettingsTab = 'general' | 'profiles' | 'keys' | 'map' | 'developer' | 'about'

export function SettingsPage() {
  const { t } = useTranslation()
  const [activeTab, setActiveTab] = useState<SettingsTab>('general')

  const navItems: { id: SettingsTab; label: string; icon: typeof Sliders }[] = [
    { id: 'general', label: t('settings.tabs.general'), icon: Sliders },
    { id: 'profiles', label: t('settings.tabs.profiles'), icon: Radio },
    { id: 'keys', label: t('settings.tabs.keys'), icon: KeyRound },
    { id: 'map', label: t('settings.tabs.map'), icon: MapIcon },
    { id: 'developer', label: t('settings.tabs.developer'), icon: Code2 },
    { id: 'about', label: t('settings.tabs.about'), icon: Info },
  ]

  return (
    <div className="h-full min-h-0 w-full flex flex-col md:flex-row overflow-hidden bg-bg">
      {/* Left Navigation (Desktop) / Horizontal Tabs (Narrow) */}
      <nav
        aria-label="Ayarlar Gezinme"
        className="w-full md:w-60 shrink-0 border-b md:border-b-0 md:border-r border-border bg-surface p-2 md:p-4 flex md:flex-col gap-1 overflow-x-auto md:overflow-y-auto"
      >
        <div className="hidden md:block mb-3 px-2">
          <h1 className="text-xl font-bold tracking-tight text-fg">{t('settings.title')}</h1>
        </div>

        {navItems.map((item) => {
          const Icon = item.icon
          const isActive = activeTab === item.id
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setActiveTab(item.id)}
              className={cn(
                'min-h-[44px] px-3.5 py-2.5 rounded-lg text-xs font-semibold flex items-center gap-2.5 transition-all cursor-pointer whitespace-nowrap',
                isActive
                  ? 'bg-primary text-primary-fg shadow-xs'
                  : 'text-fg-muted hover:text-fg hover:bg-surface-2',
              )}
            >
              <Icon className="w-4 h-4 shrink-0" />
              <span>{item.label}</span>
            </button>
          )
        })}
      </nav>

      {/* Main Content Area */}
      <main className="flex-1 min-h-0 h-full overflow-y-auto p-4 sm:p-6 md:p-8">
        <div className="max-w-3xl pb-12">
          {activeTab === 'general' && <GeneralSettings />}
          {activeTab === 'profiles' && <ProfileSettings />}
          {activeTab === 'keys' && <SigningKeySettings />}
          {activeTab === 'map' && <MapSettings />}
          {activeTab === 'developer' && <DeveloperSettings />}
          {activeTab === 'about' && <AboutSettings />}
        </div>
      </main>
    </div>
  )
}
