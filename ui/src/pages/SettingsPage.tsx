import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertTriangle } from 'lucide-react'
import { getAppInfo, type AppInfo } from '@/lib/tauri'
import { applyTheme, loadTheme, type Theme } from '@/lib/theme'
import { useConnection } from '@/store/connection'

export function SettingsPage() {
  const { t, i18n } = useTranslation()
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null)
  const [theme, setTheme] = useState<Theme>(loadTheme)
  const allowBlockedArm = useConnection((s) => s.allowBlockedArm)
  const setAllowBlockedArm = useConnection((s) => s.setAllowBlockedArm)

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
    // The dev arm override is owned by the store (persisted) and pushed to the bridge on
    // change and on every connect; do not pull it back from the bridge here (after an app
    // restart the bridge says "false" and would silently undo the user's choice).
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

  const handleThemeChange = (newTheme: Theme) => {
    setTheme(newTheme)
    applyTheme(newTheme)
  }

  const currentLanguage = i18n.resolvedLanguage ?? i18n.language ?? 'tr'

  return (
    <div className="h-full min-h-0 w-full overflow-y-auto">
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
            onChange={(e) => handleThemeChange(e.target.value === 'dark' ? 'dark' : 'light')}
            className="min-h-touch px-3 py-2 bg-bg border border-border rounded text-sm text-fg outline-none focus:border-info"
          >
            <option value="light">{t('settings.themes.light')}</option>
            <option value="dark">{t('settings.themes.dark')}</option>
          </select>
        </div>

        {/* Developer / Geliştirici block */}
        <div className="bg-surface border border-border p-4 rounded space-y-3">
          <div className="flex items-center gap-2">
            <h2 className="text-base font-semibold text-fg">{t('settings.developer.title')}</h2>
            <span className="text-xs px-2 py-0.5 rounded bg-warning/10 text-warning font-semibold border border-warning/20">
              Dev / SITL
            </span>
          </div>

          <div className="flex items-start justify-between gap-4 pt-1">
            <div className="space-y-1">
              <label
                htmlFor="allow-blocked-arm-toggle"
                className="text-sm font-medium text-fg cursor-pointer select-none"
              >
                {t('settings.developer.allowBlockedArm')}
              </label>
              <p className="text-xs text-fg-muted">
                {t('settings.developer.allowBlockedArmDesc')}
              </p>
            </div>
            <div className="min-h-touch flex items-center">
              <input
                id="allow-blocked-arm-toggle"
                data-testid="allow-blocked-arm-toggle"
                type="checkbox"
                checked={allowBlockedArm}
                onChange={(e) => void setAllowBlockedArm(e.target.checked)}
                className="w-5 h-5 rounded border-border text-info focus:ring-info cursor-pointer"
              />
            </div>
          </div>

          <div
            role="alert"
            className="p-3 rounded-lg bg-danger/10 border border-danger/30 text-danger text-xs font-semibold flex items-start gap-2"
          >
            <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
            <span>{t('settings.developer.allowBlockedArmWarning')}</span>
          </div>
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
  </div>
)
}
