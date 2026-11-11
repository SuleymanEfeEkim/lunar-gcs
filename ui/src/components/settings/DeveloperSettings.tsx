import { useTranslation } from 'react-i18next'
import { AlertTriangle } from 'lucide-react'
import { useConnection } from '@/store/connection'

export function DeveloperSettings() {
  const { t } = useTranslation()
  const allowBlockedArm = useConnection((s) => s.allowBlockedArm)
  const setAllowBlockedArm = useConnection((s) => s.setAllowBlockedArm)

  return (
    <div className="space-y-6">
      <div className="flex items-center gap-2">
        <h2 className="text-title text-fg">{t('settings.developer.title')}</h2>
        <span className="text-xs px-1.5 py-0.5 rounded-badge bg-warn-bg text-warn font-semibold border border-warn/30">
          Dev / SITL
        </span>
      </div>

      <div className="bg-surface border border-border p-4 rounded-ctl space-y-4">
        <div className="flex items-start justify-between gap-4">
          <div className="space-y-1">
            <label
              htmlFor="allow-blocked-arm-toggle"
              className="text-sm font-semibold text-fg cursor-pointer select-none block"
            >
              {t('settings.developer.allowBlockedArm')}
            </label>
            <p className="text-xs text-fg-muted leading-relaxed mt-0.5">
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
              className="w-4 h-4 rounded-ctl border-border text-info focus:ring-0 cursor-pointer"
            />
          </div>
        </div>

        <div
          role="alert"
          className="p-3 rounded-ctl bg-danger-bg border border-danger/30 text-danger text-xs font-semibold flex items-start gap-2.5 leading-relaxed"
        >
          <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
          <span>{t('settings.developer.allowBlockedArmWarning')}</span>
        </div>
      </div>
    </div>
  )
}
