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
        <h2 className="text-lg font-bold text-fg">{t('settings.developer.title')}</h2>
        <span className="text-xs px-2 py-0.5 rounded bg-warning/10 text-warning font-semibold border border-warning/20">
          Dev / SITL
        </span>
      </div>

      <div className="bg-surface border border-border p-5 rounded-xl space-y-4 shadow-xs">
        <div className="flex items-start justify-between gap-4">
          <div className="space-y-1">
            <label
              htmlFor="allow-blocked-arm-toggle"
              className="text-sm font-semibold text-fg cursor-pointer select-none block"
            >
              {t('settings.developer.allowBlockedArm')}
            </label>
            <p className="text-xs text-fg-muted leading-relaxed">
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
          className="p-3.5 rounded-lg bg-danger/10 border border-danger/30 text-danger text-xs font-semibold flex items-start gap-2.5 leading-relaxed"
        >
          <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
          <span>{t('settings.developer.allowBlockedArmWarning')}</span>
        </div>
      </div>
    </div>
  )
}
