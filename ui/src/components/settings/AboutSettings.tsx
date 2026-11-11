import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Info, ShieldCheck } from 'lucide-react'
import { getAppInfo, type AppInfo } from '@/lib/tauri'

export function AboutSettings() {
  const { t } = useTranslation()
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null)

  useEffect(() => {
    let mounted = true
    void getAppInfo()
      .then((info) => {
        if (mounted) setAppInfo(info)
      })
      .catch(() => {
        if (mounted) setAppInfo(null)
      })
    return () => {
      mounted = false
    }
  }, [])

  return (
    <div className="space-y-6">
      <div>
        <h2 className="text-title text-fg">{t('settings.about.title')}</h2>
        <p className="text-xs text-fg-muted mt-1">Uygulama sürüm bilgileri ve lisanslar</p>
      </div>

      <div className="space-y-4">
        {/* Version Info Card */}
        <div className="bg-surface border border-border p-4 rounded-ctl space-y-4">
          <div className="flex items-center gap-3">
            <div className="w-9 h-9 rounded-ctl bg-info-bg text-info flex items-center justify-center font-bold text-base">
              L
            </div>
            <div>
              <h3 className="text-sm font-semibold text-fg">LunarUAV GCS</h3>
              <p className="text-xs text-fg-muted mt-0.5">Modular ArduPilot Ground Control Station</p>
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-2 border-t border-border text-sm">
            <div className="p-3 bg-surface-2 rounded-ctl border border-border">
              <span className="text-xs text-fg-muted block">{t('settings.about.appVersion')}</span>
              <span className="font-mono font-semibold text-fg text-sm tabular-nums">{appInfo?.app_version ?? '0.1.0'}</span>
            </div>
            <div className="p-3 bg-surface-2 rounded-ctl border border-border">
              <span className="text-xs text-fg-muted block">{t('settings.about.coreVersion')}</span>
              <span className="font-mono font-semibold text-fg text-sm tabular-nums">{appInfo?.core_version ?? '0.1.0'}</span>
            </div>
          </div>
        </div>

        {/* License & Open Source */}
        <div className="bg-surface border border-border p-4 rounded-ctl space-y-3">
          <div className="flex items-center gap-2">
            <ShieldCheck className="w-4 h-4 text-ok" />
            <h3 className="text-sm font-semibold text-fg">{t('settings.about.licence')}</h3>
          </div>
          <p className="text-xs text-fg-muted leading-relaxed">
            {t('settings.about.licenceDesc')}
          </p>
          <div className="p-3 rounded-ctl bg-surface-2 border border-border flex items-start gap-2.5 text-xs text-fg-muted">
            <Info className="w-4 h-4 text-info shrink-0 mt-0.5" />
            <span>
              Bu yazılım ArduPilot / MAVLink protokolü ile uyumludur. GPL lisanslı harici yazılımlardan doğrudan kod kopyalanmamış olup temiz oda tasarımına (cleanroom) uygundur.
            </span>
          </div>
        </div>
      </div>
    </div>
  )
}
