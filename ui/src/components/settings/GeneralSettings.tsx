import { useTranslation } from 'react-i18next'
import { applyTheme, loadTheme, type Theme } from '@/lib/theme'
import { useSettingsStore, type AltUnit, type SpeedUnit } from '@/store/settings'
import { useState } from 'react'

export function GeneralSettings() {
  const { t, i18n } = useTranslation()
  const [theme, setTheme] = useState<Theme>(loadTheme)
  const altUnit = useSettingsStore((s) => s.altUnit)
  const speedUnit = useSettingsStore((s) => s.speedUnit)
  const setAltUnit = useSettingsStore((s) => s.setAltUnit)
  const setSpeedUnit = useSettingsStore((s) => s.setSpeedUnit)

  const handleLanguageChange = (newLang: string) => {
    void i18n.changeLanguage(newLang)
    if (typeof document !== 'undefined') {
      document.documentElement.lang = newLang
    }
  }

  const handleThemeChange = (newTheme: Theme) => {
    setTheme(newTheme)
    applyTheme(newTheme)
  }

  const currentLanguage = i18n.resolvedLanguage ?? i18n.language ?? 'tr'

  return (
    <div className="space-y-6">
      <div>
        <h2 className="text-title text-fg">{t('settings.tabs.general')}</h2>
        <p className="text-xs text-fg-muted mt-1">{t('settings.language')} & {t('settings.theme')}</p>
      </div>

      <div className="space-y-4">
        {/* Language select */}
        <div className="bg-surface border border-border p-4 rounded-ctl flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div>
            <label htmlFor="language-select" className="text-sm font-semibold text-fg block">
              {t('settings.language')}
            </label>
            <p className="text-xs text-fg-muted mt-0.5">Arayüz görüntüleme dili / Interface display language</p>
          </div>
          <select
            id="language-select"
            value={currentLanguage}
            onChange={(e) => handleLanguageChange(e.target.value)}
            className="min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control text-fg outline-none focus:border-info cursor-pointer"
          >
            <option value="tr">{t('settings.languages.tr')}</option>
            <option value="en">{t('settings.languages.en')}</option>
          </select>
        </div>

        {/* Theme select */}
        <div className="bg-surface border border-border p-4 rounded-ctl flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div>
            <label htmlFor="theme-select" className="text-sm font-semibold text-fg block">
              {t('settings.theme')}
            </label>
            <p className="text-xs text-fg-muted mt-0.5">Yüksek kontrastlı açık veya koyu renk paleti</p>
          </div>
          <select
            id="theme-select"
            value={theme}
            onChange={(e) => handleThemeChange(e.target.value === 'dark' ? 'dark' : 'light')}
            className="min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control text-fg outline-none focus:border-info cursor-pointer"
          >
            <option value="light">{t('settings.themes.light')}</option>
            <option value="dark">{t('settings.themes.dark')}</option>
          </select>
        </div>

        {/* Units Section */}
        <div className="bg-surface border border-border p-4 rounded-ctl space-y-4">
          <h3 className="label-caps text-fg-muted">{t('settings.units.title')}</h3>

          {/* Altitude Unit */}
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 pt-1 border-t border-border">
            <div>
              <label htmlFor="alt-unit-select" className="text-sm font-medium text-fg block">
                {t('settings.units.altitude')}
              </label>
              <p className="text-xs text-fg-muted mt-0.5">İrtifa ve yükseklik ölçümlerinde kullanılır</p>
            </div>
            <select
              id="alt-unit-select"
              value={altUnit}
              onChange={(e) => setAltUnit(e.target.value as AltUnit)}
              className="min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control text-fg outline-none focus:border-info cursor-pointer"
            >
              <option value="m">{t('settings.units.meters')}</option>
              <option value="ft">{t('settings.units.feet')}</option>
            </select>
          </div>

          {/* Speed Unit */}
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 pt-1 border-t border-border">
            <div>
              <label htmlFor="speed-unit-select" className="text-sm font-medium text-fg block">
                {t('settings.units.speed')}
              </label>
              <p className="text-xs text-fg-muted mt-0.5">Yer hızı ve tırmanma hızı telemetri ölçümlerinde kullanılır</p>
            </div>
            <select
              id="speed-unit-select"
              value={speedUnit}
              onChange={(e) => setSpeedUnit(e.target.value as SpeedUnit)}
              className="min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control text-fg outline-none focus:border-info cursor-pointer"
            >
              <option value="m/s">{t('settings.units.ms')}</option>
              <option value="km/h">{t('settings.units.kmh')}</option>
            </select>
          </div>
        </div>
      </div>
    </div>
  )
}
