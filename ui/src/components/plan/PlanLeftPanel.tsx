import { useTranslation } from 'react-i18next'
import {
  ArrowDown,
  ArrowUp,
  Circle,
  Clock,
  Compass,
  MapPin,
  Pentagon,
  Shield,
  Trash2,
} from 'lucide-react'
import { useMissionStore } from '@/store/mission'
import { calculateFlightTime, calculateRouteDistance } from '@/lib/mission'
import { cn } from '@/lib/utils'

const SUPPORTED_COMMANDS = [
  { id: 16, name: 'Hedef Noktası (WAYPOINT)' },
  { id: 19, name: 'Havada Bekle (LOITER_TIME)' },
  { id: 20, name: 'Eve Dön (RTL)' },
  { id: 21, name: 'İniş Yap (LAND)' },
  { id: 22, name: 'Kalkış (TAKEOFF)' },
  { id: 178, name: 'Hız Değiştir (DO_CHANGE_SPEED)' },
  { id: 201, name: 'Kamera Odağı (DO_SET_ROI)' },
  { id: 177, name: 'Komuta Atla (DO_JUMP)' },
]

function getCommandName(cmd: number): string {
  const found = SUPPORTED_COMMANDS.find((c) => c.id === cmd)
  if (found) return found.name
  return `Komut #${cmd}`
}

function formatDistance(distM: number): string {
  if (distM < 1000) {
    return `${Math.round(distM)} m`
  }
  return `${(distM / 1000).toFixed(2)} km`
}

function formatFlightTime(timeS: number): string {
  if (timeS < 60) {
    return `${Math.round(timeS)} sn`
  }
  const min = Math.floor(timeS / 60)
  const sec = Math.round(timeS % 60)
  return `${min} dk ${sec} sn`
}

export function PlanLeftPanel() {
  const { t } = useTranslation()

  const items = useMissionStore((s) => s.items)
  const onVehicle = useMissionStore((s) => s.onVehicle)
  const copyVehicleToDraft = useMissionStore((s) => s.copyVehicleToDraft)
  const selectedItemSeq = useMissionStore((s) => s.selectedItemSeq)
  const selectItem = useMissionStore((s) => s.selectItem)
  const updateItem = useMissionStore((s) => s.updateItem)
  const removeItem = useMissionStore((s) => s.removeItem)
  const moveItem = useMissionStore((s) => s.moveItem)

  const activeTab = useMissionStore((s) => s.activeTab)
  const fencePolygons = useMissionStore((s) => s.fencePolygons)
  const fenceCircles = useMissionStore((s) => s.fenceCircles)
  const removeFencePolygon = useMissionStore((s) => s.removeFencePolygon)
  const toggleFencePolygonInclusion = useMissionStore((s) => s.toggleFencePolygonInclusion)
  const removeFenceCircle = useMissionStore((s) => s.removeFenceCircle)
  const toggleFenceCircleInclusion = useMissionStore((s) => s.toggleFenceCircleInclusion)
  const fenceDrawMode = useMissionStore((s) => s.fenceDrawMode)
  const setFenceDrawMode = useMissionStore((s) => s.setFenceDrawMode)
  const fenceInclusion = useMissionStore((s) => s.fenceInclusion)
  const setFenceInclusion = useMissionStore((s) => s.setFenceInclusion)
  const clearFences = useMissionStore((s) => s.clearFences)

  const rallyPoints = useMissionStore((s) => s.rallyPoints)
  const removeRallyPoint = useMissionStore((s) => s.removeRallyPoint)
  const clearRallyPoints = useMissionStore((s) => s.clearRallyPoints)

  const totalDistM = calculateRouteDistance(items)
  const totalTimeS = calculateFlightTime(items, 5)

  const selectedItem = items.find((it) => it.seq === selectedItemSeq)

  return (
    <aside
      data-testid="plan-left-panel"
      className="w-full md:w-80 lg:w-96 h-full flex flex-col bg-surface border-r border-border shrink-0 select-none overflow-hidden"
    >
      <div className="flex-1 overflow-y-auto overscroll-contain p-3 space-y-3">
        {/* TAB 1: MISSION */}
        {activeTab === 'mission' && (
          <>
            {/* Totals Summary Card */}
            <div
              data-testid="plan-totals-card"
              className="p-3 rounded-xl bg-surface-2 border border-border space-y-2 shadow-sm"
            >
              <div className="text-xs font-bold uppercase tracking-wider text-fg-muted flex items-center justify-between">
                <span>{t('plan.totals.cardTitle', 'Görev Özeti')}</span>
                <span className="font-mono text-fg font-bold">
                  {items.length} {t('plan.totals.itemsCount', 'öğe')}
                </span>
              </div>

              <div className="grid grid-cols-2 gap-2 pt-1">
                <div className="flex items-center gap-2 p-2 rounded-lg bg-surface border border-border">
                  <Compass className="w-4 h-4 text-info shrink-0" aria-hidden="true" />
                  <div>
                    <div className="text-[10px] text-fg-muted font-semibold">
                      {t('plan.totals.distance', 'Mesafe')}
                    </div>
                    <div className="text-sm font-bold text-fg font-mono">
                      {formatDistance(totalDistM)}
                    </div>
                  </div>
                </div>

                <div className="flex items-center gap-2 p-2 rounded-lg bg-surface border border-border">
                  <Clock className="w-4 h-4 text-warning shrink-0" aria-hidden="true" />
                  <div>
                    <div className="text-[10px] text-fg-muted font-semibold">
                      {t('plan.totals.estTime', 'Tahmini Süre')}
                    </div>
                    <div className="text-sm font-bold text-fg font-mono">
                      {formatFlightTime(totalTimeS)}
                    </div>
                  </div>
                </div>
              </div>
            </div>

            {/* Waypoints List */}
            <div className="space-y-1.5">
              <div className="text-xs font-bold text-fg-muted flex items-center justify-between px-1">
                <span>{t('plan.items.listTitle', 'Waypoint Sıralaması')}</span>
              </div>

              {items.length === 0 ? (
                <div
                  data-testid="plan-empty-items-hint"
                  className="p-6 text-center rounded-xl border border-dashed border-border bg-surface-2/50 text-fg-muted text-xs space-y-2"
                >
                  <MapPin className="w-6 h-6 mx-auto text-fg-muted/60" aria-hidden="true" />
                  <p className="font-semibold">{t('plan.items.empty', 'Henüz waypoint eklenmedi.')}</p>
                  <p className="text-[11px]">{t('plan.items.emptyHint', 'Haritaya tıklayarak yeni rota noktaları belirleyin.')}</p>
                  {onVehicle && onVehicle.filter((it) => it.seq !== 0).length > 0 && (
                    <button
                      type="button"
                      data-testid="plan-open-vehicle-mission-panel-button"
                      onClick={copyVehicleToDraft}
                      className="min-h-touch mt-2 px-3 py-1.5 rounded-lg bg-info/10 hover:bg-info/20 border border-info/40 text-info font-bold text-xs transition-colors cursor-pointer"
                    >
                      {t('plan.status.openVehicleMission', 'Araçtaki görevi düzenlemek için aç')}
                    </button>
                  )}
                </div>
              ) : (
                <div className="space-y-1.5 max-h-56 overflow-y-auto overscroll-contain pr-0.5">
                  {items.map((it, idx) => {
                    const isSelected = it.seq === selectedItemSeq
                    return (
                      <div
                        key={it.seq}
                        data-testid={`plan-item-row-${it.seq}`}
                        onClick={() => selectItem(it.seq)}
                        className={cn(
                          'p-2 rounded-xl border flex items-center justify-between gap-2 text-xs transition-all cursor-pointer',
                          isSelected
                            ? 'bg-info/10 border-info shadow-sm'
                            : 'bg-surface hover:bg-surface-2 border-border',
                        )}
                      >
                        <div className="flex items-center gap-2 min-w-0">
                          <span
                            className={cn(
                              'w-6 h-6 rounded-full font-bold flex items-center justify-center shrink-0 text-xs font-mono',
                              isSelected ? 'bg-info text-white' : 'bg-surface-3 text-fg',
                            )}
                          >
                            {it.seq}
                          </span>
                          <div className="min-w-0">
                            <div className="font-bold text-fg truncate">
                              {getCommandName(it.command)}
                            </div>
                            <div className="text-[11px] text-fg-muted font-mono">
                              İrtifa: {Math.round(it.z)}m
                            </div>
                          </div>
                        </div>

                        {/* Controls */}
                        <div
                          className="flex items-center gap-1 shrink-0"
                          onClick={(e) => e.stopPropagation()}
                        >
                          <button
                            type="button"
                            disabled={idx === 0}
                            onClick={() => moveItem(idx, idx - 1)}
                            className="w-7 h-7 rounded-lg flex items-center justify-center bg-surface-2 hover:bg-surface-3 disabled:opacity-30 disabled:cursor-not-allowed text-fg cursor-pointer"
                            aria-label={t('plan.items.moveUp', 'Yukarı taşı')}
                          >
                            <ArrowUp className="w-3.5 h-3.5" aria-hidden="true" />
                          </button>
                          <button
                            type="button"
                            disabled={idx === items.length - 1}
                            onClick={() => moveItem(idx, idx + 1)}
                            className="w-7 h-7 rounded-lg flex items-center justify-center bg-surface-2 hover:bg-surface-3 disabled:opacity-30 disabled:cursor-not-allowed text-fg cursor-pointer"
                            aria-label={t('plan.items.moveDown', 'Aşağı taşı')}
                          >
                            <ArrowDown className="w-3.5 h-3.5" aria-hidden="true" />
                          </button>
                          <button
                            type="button"
                            onClick={() => removeItem(it.seq)}
                            className="w-7 h-7 rounded-lg flex items-center justify-center bg-danger/10 text-danger hover:bg-danger/20 transition-colors cursor-pointer"
                            aria-label={t('plan.items.delete', 'Sil')}
                          >
                            <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                          </button>
                        </div>
                      </div>
                    )
                  })}
                </div>
              )}
            </div>

            {/* Selected Item Editor */}
            {selectedItem && (
              <div
                data-testid="plan-item-detail-panel"
                className="p-3 rounded-xl bg-surface-2 border border-border space-y-3 shadow-sm animate-in fade-in duration-100"
              >
                <div className="flex items-center justify-between border-b border-border pb-2">
                  <div className="text-xs font-bold text-fg flex items-center gap-1.5">
                    <span className="w-5 h-5 rounded-full bg-info text-white flex items-center justify-center font-mono text-[10px]">
                      {selectedItem.seq}
                    </span>
                    <span>{t('plan.items.editorTitle', 'Nokta Detayları')}</span>
                  </div>
                  <button
                    type="button"
                    onClick={() => selectItem(null)}
                    className="text-[11px] text-fg-muted hover:text-fg font-semibold cursor-pointer"
                  >
                    {t('common.close', 'Kapat')}
                  </button>
                </div>

                {/* Command Selector */}
                <div className="space-y-1">
                  <label htmlFor="plan-item-command-select" className="text-[11px] font-bold text-fg-muted">
                    {t('plan.items.command', 'Komut')}
                  </label>
                  <select
                    id="plan-item-command-select"
                    value={selectedItem.command}
                    onChange={(e) => updateItem(selectedItem.seq, { command: Number(e.target.value) })}
                    className="min-h-touch w-full px-2.5 py-1.5 rounded-lg bg-surface border border-border text-fg text-xs font-semibold outline-none focus:border-info cursor-pointer"
                  >
                    {SUPPORTED_COMMANDS.map((cmd) => (
                      <option key={cmd.id} value={cmd.id}>
                        {cmd.name}
                      </option>
                    ))}
                  </select>
                </div>

                {/* Altitude (z) */}
                <div className="space-y-1">
                  <label htmlFor="plan-item-altitude-input" className="text-[11px] font-bold text-fg-muted">
                    {t('plan.items.altitude', 'İrtifa (m)')}
                  </label>
                  <input
                    id="plan-item-altitude-input"
                    type="number"
                    min={1}
                    max={120}
                    value={selectedItem.z}
                    onChange={(e) => updateItem(selectedItem.seq, { z: Number(e.target.value) })}
                    className="min-h-touch w-full px-2.5 py-1.5 rounded-lg bg-surface border border-border text-fg text-xs font-bold font-mono outline-none focus:border-info"
                  />
                </div>

                {/* Command specific parameters */}
                {selectedItem.command === 16 && (
                  <div className="grid grid-cols-2 gap-2">
                    <div className="space-y-1">
                      <label htmlFor="plan-item-param1-hold-time" className="text-[11px] font-bold text-fg-muted">
                        {t('plan.items.holdTime', 'Bekleme (sn)')}
                      </label>
                      <input
                        id="plan-item-param1-hold-time"
                        type="number"
                        min={0}
                        value={selectedItem.param1}
                        onChange={(e) => updateItem(selectedItem.seq, { param1: Number(e.target.value) })}
                        className="w-full px-2 py-1 rounded bg-surface border border-border text-fg text-xs font-mono outline-none"
                      />
                    </div>
                    <div className="space-y-1">
                      <label htmlFor="plan-item-param2-accept-radius" className="text-[11px] font-bold text-fg-muted">
                        {t('plan.items.acceptanceRadius', 'Yarıçap (m)')}
                      </label>
                      <input
                        id="plan-item-param2-accept-radius"
                        type="number"
                        min={0}
                        value={selectedItem.param2}
                        onChange={(e) => updateItem(selectedItem.seq, { param2: Number(e.target.value) })}
                        className="w-full px-2 py-1 rounded bg-surface border border-border text-fg text-xs font-mono outline-none"
                      />
                    </div>
                  </div>
                )}

                {selectedItem.command === 19 && (
                  <div className="space-y-1">
                    <label htmlFor="plan-item-param1-loiter-time" className="text-[11px] font-bold text-fg-muted">
                      {t('plan.items.holdTime', 'Bekleme Süresi (sn)')}
                    </label>
                    <input
                      id="plan-item-param1-loiter-time"
                      type="number"
                      min={1}
                      value={selectedItem.param1}
                      onChange={(e) => updateItem(selectedItem.seq, { param1: Number(e.target.value) })}
                      className="w-full px-2 py-1 rounded bg-surface border border-border text-fg text-xs font-mono outline-none"
                    />
                  </div>
                )}

                {selectedItem.command === 178 && (
                  <div className="space-y-1">
                    <label htmlFor="plan-item-param2-speed" className="text-[11px] font-bold text-fg-muted">
                      {t('plan.items.speed', 'Hedef Hız (m/s)')}
                    </label>
                    <input
                      id="plan-item-param2-speed"
                      type="number"
                      min={1}
                      max={30}
                      value={selectedItem.param2}
                      onChange={(e) => updateItem(selectedItem.seq, { param2: Number(e.target.value) })}
                      className="w-full px-2 py-1 rounded bg-surface border border-border text-fg text-xs font-mono outline-none"
                    />
                  </div>
                )}

                {selectedItem.command === 177 && (
                  <div className="grid grid-cols-2 gap-2">
                    <div className="space-y-1">
                      <label htmlFor="plan-item-param1-jump-seq" className="text-[11px] font-bold text-fg-muted">
                        {t('plan.items.targetSeq', 'Hedef Sıra')}
                      </label>
                      <input
                        id="plan-item-param1-jump-seq"
                        type="number"
                        min={1}
                        value={selectedItem.param1}
                        onChange={(e) => updateItem(selectedItem.seq, { param1: Number(e.target.value) })}
                        className="w-full px-2 py-1 rounded bg-surface border border-border text-fg text-xs font-mono outline-none"
                      />
                    </div>
                    <div className="space-y-1">
                      <label htmlFor="plan-item-param2-jump-repeat" className="text-[11px] font-bold text-fg-muted">
                        {t('plan.items.repeatCount', 'Tekrar Sayısı')}
                      </label>
                      <input
                        id="plan-item-param2-jump-repeat"
                        type="number"
                        min={1}
                        value={selectedItem.param2}
                        onChange={(e) => updateItem(selectedItem.seq, { param2: Number(e.target.value) })}
                        className="w-full px-2 py-1 rounded bg-surface border border-border text-fg text-xs font-mono outline-none"
                      />
                    </div>
                  </div>
                )}
              </div>
            )}
          </>
        )}

        {/* TAB 2: GEOFENCE */}
        {activeTab === 'fence' && (
          <div data-testid="plan-fence-panel" className="space-y-3">
            {/* Drawing Mode Selector */}
            <div className="p-3 rounded-xl bg-surface-2 border border-border space-y-2.5">
              <div className="text-xs font-bold text-fg flex items-center gap-1.5">
                <Shield className="w-4 h-4 text-primary" aria-hidden="true" />
                <span>{t('plan.fence.drawingTitle', 'Geofence Sınır Araçları')}</span>
              </div>

              {/* Mode Toggle: Polygon vs Circle */}
              <div className="grid grid-cols-2 gap-1.5 p-1 bg-surface rounded-lg border border-border text-xs font-semibold">
                <button
                  type="button"
                  data-testid="fence-mode-polygon"
                  onClick={() => setFenceDrawMode('polygon')}
                  className={cn(
                    'min-h-touch py-1 px-2 rounded flex items-center justify-center gap-1.5 transition-all cursor-pointer',
                    fenceDrawMode === 'polygon'
                      ? 'bg-primary text-primary-fg font-bold shadow-sm'
                      : 'text-fg-muted hover:text-fg',
                  )}
                >
                  <Pentagon className="w-3.5 h-3.5" aria-hidden="true" />
                  <span>{t('plan.fence.modePolygon', 'Çokgen')}</span>
                </button>
                <button
                  type="button"
                  data-testid="fence-mode-circle"
                  onClick={() => setFenceDrawMode('circle')}
                  className={cn(
                    'min-h-touch py-1 px-2 rounded flex items-center justify-center gap-1.5 transition-all cursor-pointer',
                    fenceDrawMode === 'circle'
                      ? 'bg-primary text-primary-fg font-bold shadow-sm'
                      : 'text-fg-muted hover:text-fg',
                  )}
                >
                  <Circle className="w-3.5 h-3.5" aria-hidden="true" />
                  <span>{t('plan.fence.modeCircle', 'Çember')}</span>
                </button>
              </div>

              {/* Inclusion / Exclusion Switch */}
              <div className="space-y-1">
                <span className="text-[11px] font-bold text-fg-muted">
                  {t('plan.fence.typeLabel', 'Sınır Türü:')}
                </span>
                <div className="grid grid-cols-2 gap-1.5 text-xs font-semibold">
                  <button
                    type="button"
                    onClick={() => setFenceInclusion(true)}
                    className={cn(
                      'min-h-touch py-1.5 px-2 rounded-lg border flex items-center justify-center gap-1 transition-all cursor-pointer',
                      fenceInclusion
                        ? 'bg-ok/15 border-ok text-ok font-bold'
                        : 'bg-surface border-border text-fg-muted hover:text-fg',
                    )}
                  >
                    <span>{t('plan.fence.inclusion', 'Dahil Et (İçeride Kal)')}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setFenceInclusion(false)}
                    className={cn(
                      'min-h-touch py-1.5 px-2 rounded-lg border flex items-center justify-center gap-1 transition-all cursor-pointer',
                      !fenceInclusion
                        ? 'bg-danger/15 border-danger text-danger font-bold'
                        : 'bg-surface border-border text-fg-muted hover:text-fg',
                    )}
                  >
                    <span>{t('plan.fence.exclusion', 'Hariç Tut (Uzak Dur)')}</span>
                  </button>
                </div>
              </div>

              {/* Instructions */}
              <p className="text-[11px] text-fg-muted leading-relaxed">
                {fenceDrawMode === 'polygon'
                  ? t(
                      'plan.fence.polygonHint',
                      'Haritaya tıklayarak çokgen köşe noktalarını belirleyin. Kapatmak için ilk noktaya tıklayın.',
                    )
                  : t(
                      'plan.fence.circleHint',
                      'Haritada merkeze tıklayın, ardından yarıçap için ikinci bir noktaya tıklayın.',
                    )}
              </p>
            </div>

            {/* Existing Polygons */}
            {fencePolygons.length > 0 && (
              <div className="space-y-1.5">
                <div className="text-xs font-bold text-fg-muted px-1">
                  {t('plan.fence.polygonList', 'Çokgen Sınırlar')} ({fencePolygons.length})
                </div>
                {fencePolygons.map((poly) => (
                  <div
                    key={poly.id}
                    className="p-2.5 rounded-xl border border-border bg-surface flex items-center justify-between gap-2 text-xs"
                  >
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => toggleFencePolygonInclusion(poly.id)}
                        className={cn(
                          'px-2 py-0.5 rounded text-[10px] font-bold cursor-pointer transition-colors',
                          poly.inclusion
                            ? 'bg-ok/15 text-ok border border-ok/30'
                            : 'bg-danger/15 text-danger border border-danger/30',
                        )}
                      >
                        {poly.inclusion ? 'Dahil' : 'Hariç'}
                      </button>
                      <span className="font-semibold text-fg">
                        {poly.points.length} {t('plan.fence.vertices', 'köşe')}
                      </span>
                    </div>

                    <button
                      type="button"
                      onClick={() => removeFencePolygon(poly.id)}
                      className="w-7 h-7 rounded-lg flex items-center justify-center bg-danger/10 text-danger hover:bg-danger/20 transition-colors cursor-pointer"
                      aria-label={t('common.clear', 'Sil')}
                    >
                      <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                  </div>
                ))}
              </div>
            )}

            {/* Existing Circles */}
            {fenceCircles.length > 0 && (
              <div className="space-y-1.5">
                <div className="text-xs font-bold text-fg-muted px-1">
                  {t('plan.fence.circleList', 'Çember Sınırlar')} ({fenceCircles.length})
                </div>
                {fenceCircles.map((circle) => (
                  <div
                    key={circle.id}
                    className="p-2.5 rounded-xl border border-border bg-surface flex items-center justify-between gap-2 text-xs"
                  >
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => toggleFenceCircleInclusion(circle.id)}
                        className={cn(
                          'px-2 py-0.5 rounded text-[10px] font-bold cursor-pointer transition-colors',
                          circle.inclusion
                            ? 'bg-ok/15 text-ok border border-ok/30'
                            : 'bg-danger/15 text-danger border border-danger/30',
                        )}
                      >
                        {circle.inclusion ? 'Dahil' : 'Hariç'}
                      </button>
                      <span className="font-mono font-bold text-fg">
                        R = {Math.round(circle.radius)} m
                      </span>
                    </div>

                    <button
                      type="button"
                      onClick={() => removeFenceCircle(circle.id)}
                      className="w-7 h-7 rounded-lg flex items-center justify-center bg-danger/10 text-danger hover:bg-danger/20 transition-colors cursor-pointer"
                      aria-label={t('common.clear', 'Sil')}
                    >
                      <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                  </div>
                ))}
              </div>
            )}

            {(fencePolygons.length > 0 || fenceCircles.length > 0) && (
              <button
                type="button"
                onClick={clearFences}
                className="min-h-touch w-full py-2 px-3 rounded-xl border border-danger/30 bg-danger/10 hover:bg-danger/20 text-danger text-xs font-bold flex items-center justify-center gap-2 transition-colors cursor-pointer"
              >
                <Trash2 className="w-4 h-4" aria-hidden="true" />
                <span>{t('plan.fence.clearAll', 'Tüm Sınırları Temizle')}</span>
              </button>
            )}
          </div>
        )}

        {/* TAB 3: RALLY */}
        {activeTab === 'rally' && (
          <div data-testid="plan-rally-panel" className="space-y-3">
            <div className="p-3 rounded-xl bg-surface-2 border border-border space-y-2">
              <div className="text-xs font-bold text-fg flex items-center gap-1.5">
                <Compass className="w-4 h-4 text-primary" aria-hidden="true" />
                <span>{t('plan.rally.title', 'Acil İniş / Rally Noktaları')}</span>
              </div>
              <p className="text-[11px] text-fg-muted leading-relaxed">
                {t(
                  'plan.rally.hint',
                  'Haritada herhangi bir yere tıklayarak güvenli toplanma veya acil durum iniş noktası belirleyin.',
                )}
              </p>
            </div>

            {rallyPoints.length === 0 ? (
              <div className="p-6 text-center rounded-xl border border-dashed border-border bg-surface-2/50 text-fg-muted text-xs space-y-1">
                <p className="font-semibold">{t('plan.rally.empty', 'Rally noktası eklenmedi.')}</p>
              </div>
            ) : (
              <div className="space-y-1.5">
                {rallyPoints.map((rally, idx) => (
                  <div
                    key={rally.id}
                    className="p-2.5 rounded-xl border border-border bg-surface flex items-center justify-between gap-2 text-xs"
                  >
                    <div className="flex items-center gap-2">
                      <span className="w-5 h-5 rounded-full bg-surface-3 text-fg font-bold flex items-center justify-center text-[10px] font-mono">
                        R{idx + 1}
                      </span>
                      <div className="font-mono text-[11px] text-fg font-semibold">
                        {rally.point[0].toFixed(5)}, {rally.point[1].toFixed(5)} ({Math.round(rally.point[2])}m)
                      </div>
                    </div>

                    <button
                      type="button"
                      onClick={() => removeRallyPoint(rally.id)}
                      className="w-7 h-7 rounded-lg flex items-center justify-center bg-danger/10 text-danger hover:bg-danger/20 transition-colors cursor-pointer"
                      aria-label={t('common.clear', 'Sil')}
                    >
                      <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                  </div>
                ))}

                <button
                  type="button"
                  onClick={clearRallyPoints}
                  className="min-h-touch w-full py-2 px-3 rounded-xl border border-danger/30 bg-danger/10 hover:bg-danger/20 text-danger text-xs font-bold flex items-center justify-center gap-2 transition-colors cursor-pointer"
                >
                  <Trash2 className="w-4 h-4" aria-hidden="true" />
                  <span>{t('plan.rally.clearAll', 'Tüm Rally Noktalarını Temizle')}</span>
                </button>
              </div>
            )}
          </div>
        )}
      </div>
    </aside>
  )
}
