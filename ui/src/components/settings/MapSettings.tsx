import { useTranslation } from 'react-i18next'
import { useSettingsStore, type MapLayer } from '@/store/settings'

export function MapSettings() {
  const { t } = useTranslation()
  const defaultLayer = useSettingsStore((s) => s.defaultLayer)
  const followVehicleDefault = useSettingsStore((s) => s.followVehicleDefault)
  const setDefaultLayer = useSettingsStore((s) => s.setDefaultLayer)
  const setFollowVehicleDefault = useSettingsStore((s) => s.setFollowVehicleDefault)

  return (
    <div className="space-y-6">
      <div>
        <h2 className="text-lg font-bold text-fg">{t('settings.map.title')}</h2>
        <p className="text-xs text-fg-muted mt-1">Uçuş ve Plan ekranlarındaki harita katmanı ve izleme davranışları</p>
      </div>

      <div className="space-y-4">
        {/* Default Layer */}
        <div className="bg-surface border border-border p-4 rounded-lg flex flex-col sm:flex-row sm:items-center justify-between gap-3 shadow-xs">
          <div>
            <label htmlFor="map-layer-select" className="text-sm font-semibold text-fg block">
              {t('settings.map.defaultLayer')}
            </label>
            <p className="text-xs text-fg-muted">Uygulama açılışında seçilen harita döşeme katmanı</p>
          </div>
          <select
            id="map-layer-select"
            value={defaultLayer}
            onChange={(e) => setDefaultLayer(e.target.value as MapLayer)}
            className="min-h-touch px-3 py-2 bg-bg border border-border rounded-lg text-sm text-fg outline-none focus:border-info cursor-pointer"
          >
            <option value="satellite">{t('settings.map.layers.satellite')}</option>
            <option value="street">{t('settings.map.layers.street')}</option>
            <option value="hybrid">{t('settings.map.layers.hybrid')}</option>
            <option value="dark">{t('settings.map.layers.dark')}</option>
          </select>
        </div>

        {/* Follow Vehicle */}
        <div className="bg-surface border border-border p-4 rounded-lg flex items-start justify-between gap-4 shadow-xs">
          <div className="space-y-1">
            <label
              htmlFor="follow-vehicle-toggle"
              className="text-sm font-semibold text-fg cursor-pointer select-none block"
            >
              {t('settings.map.followVehicle')}
            </label>
            <p className="text-xs text-fg-muted">
              {t('settings.map.followVehicleDesc')}
            </p>
          </div>
          <div className="min-h-touch flex items-center">
            <input
              id="follow-vehicle-toggle"
              type="checkbox"
              checked={followVehicleDefault}
              onChange={(e) => setFollowVehicleDefault(e.target.checked)}
              className="w-5 h-5 rounded border-border text-info focus:ring-info cursor-pointer"
            />
          </div>
        </div>
      </div>
    </div>
  )
}
