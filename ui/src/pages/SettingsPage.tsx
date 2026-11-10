import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { getAppInfo, type AppInfo } from '@/lib/tauri'

export function SettingsPage() {
  const { t, i18n } = useTranslation()
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null)
  const [theme, setTheme] = useState<'light' | 'dark'>(() => {
    if (typeof document !== 'undefined' && document.documentElement.dataset.theme === 'dark') {
      return 'dark'
    }
    return 'light'
  })

  useEffect(() => {
    let mounted = true
    void getAppInfo()
      .then((info) => {
        if (mounted) {
          setAppInfo(info)
        }
      })
      .catch(() => {
        if (mounted) {
          setAppInfo(null)
        }
      })
    return () => {
      mounted = false
    }
  }, [])

  const handleLanguageChange = (newLang: string) => {
    void i18n.changeLanguage(newLang)
    if (typeof document !== 'undefined') {
      document.documentElement.lang = newLang
    }
  }

  const handleThemeChange = (newTheme: 'light' | 'dark') => {
    setTheme(newTheme)
    if (typeof document !== 'undefined') {
      document.documentElement.dataset.theme = newTheme
    }
  }

  const currentLanguage = i18n.resolvedLanguage ?? i18n.language ?? 'tr'

  return (
    <div className="max-w-2xl space-y-6">
      <h1 className="text-2xl font-bold tracking-tight text-fg">{t('pages.settings.title')}</h1>

      <div className="space-y-4">
        {/* Language select */}
        <div className="bg-surface border border-border p-4 rounded flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <label htmlFor="language-select" className="text-sm font-medium text-fg">
            {t('settings.language')}
          </label>
          <select
            id="language-select"
            value={currentLanguage}
            onChange={(e) => handleLanguageChange(e.target.value)}
            className="min-h-touch px-3 py-2 bg-bg border border-border rounded text-sm text-fg outline-none focus:border-info"
          >
            <option value="tr">{t('settings.languages.tr')}</option>
            <option value="en">{t('settings.languages.en')}</option>
          </select>
        </div>

        {/* Theme select */}
        <div className="bg-surface border border-border p-4 rounded flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <label htmlFor="theme-select" className="text-sm font-medium text-fg">
            {t('settings.theme')}
          </label>
          <select
            id="theme-select"
            value={theme}
            onChange={(e) => handleThemeChange(e.target.value as 'light' | 'dark')}
            className="min-h-touch px-3 py-2 bg-bg border border-border rounded text-sm text-fg outline-none focus:border-info"
          >
            <option value="light">{t('settings.themes.light')}</option>
            <option value="dark">{t('settings.themes.dark')}</option>
          </select>
        </div>

        {/* About block */}
        <div className="bg-surface border border-border p-4 rounded space-y-3">
          <h2 className="text-base font-semibold text-fg">{t('settings.about.title')}</h2>
          <div className="grid grid-cols-2 gap-2 text-sm">
            <span className="text-fg-muted">{t('settings.about.appVersion')}</span>
            <span className="font-mono text-fg text-right">{appInfo?.app_version ?? '—'}</span>
            <span className="text-fg-muted">{t('settings.about.coreVersion')}</span>
            <span className="font-mono text-fg text-right">{appInfo?.core_version ?? '—'}</span>
          </div>
        </div>
      </div>
    </div>
  )
}
