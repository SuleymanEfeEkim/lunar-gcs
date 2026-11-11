import { useState, useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { Check, Loader2 } from 'lucide-react'
import { useParamsStore } from '@/store/params'
import { useSetupStore } from '@/store/setup'

export function FrameStep() {
  const { t } = useTranslation()
  const params = useParamsStore((s) => s.params)
  const isWriting = useParamsStore((s) => s.isWriting)
  const writeParam = useParamsStore((s) => s.writeParam)
  const markStepCompleted = useSetupStore((s) => s.markStepCompleted)

  const frameClassParam = params.find((p) => p.name === 'FRAME_CLASS')
  const frameTypeParam = params.find((p) => p.name === 'FRAME_TYPE')

  const [frameClass, setFrameClass] = useState<number>(1)
  const [frameType, setFrameType] = useState<number>(1)
  const [saveSuccess, setSaveSuccess] = useState(false)

  useEffect(() => {
    if (frameClassParam?.value != null) {
      setFrameClass(Math.round(frameClassParam.value))
    }
    if (frameTypeParam?.value != null) {
      setFrameType(Math.round(frameTypeParam.value))
    }
    if (frameClassParam?.value != null && frameTypeParam?.value != null) {
      markStepCompleted('frame', true)
    }
  }, [frameClassParam, frameTypeParam, markStepCompleted])

  const handleSave = async () => {
    setSaveSuccess(false)
    useParamsStore.getState().setDraftValue('FRAME_CLASS', frameClass)
    useParamsStore.getState().setDraftValue('FRAME_TYPE', frameType)

    const ok1 = await writeParam('FRAME_CLASS', true)
    const ok2 = await writeParam('FRAME_TYPE', true)
    if (ok1 && ok2) {
      setSaveSuccess(true)
      markStepCompleted('frame', true)
      setTimeout(() => setSaveSuccess(false), 3000)
    }
  }

  return (
    <div className="space-y-6 max-w-3xl">
      <div>
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.frame.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.frame.desc')}</p>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {/* Frame Class Selector */}
        <div className="p-4 bg-panel rounded-xl border border-border space-y-3">
          <label htmlFor="frame-class-select" className="block text-sm font-semibold text-fg">
            {t('setup.frame.classLabel')}
          </label>
          <select
            id="frame-class-select"
            value={frameClass}
            onChange={(e) => setFrameClass(Number(e.target.value))}
            className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-lg border border-border focus:ring-2 focus:ring-primary focus:outline-none"
          >
            <option value={1}>Quad (4 Motor)</option>
            <option value={2}>Hexa (6 Motor)</option>
            <option value={3}>Octa (8 Motor)</option>
            <option value={4}>OctaQuad (8 Motor Koaksiyel)</option>
            <option value={5}>Y6 (6 Motor Y-Tipi)</option>
          </select>
          <p className="text-xs text-fg-muted">
            {t('setup.frame.classHint')} (FRAME_CLASS: {frameClassParam?.value ?? t('common.noData')})
          </p>
        </div>

        {/* Frame Type Selector */}
        <div className="p-4 bg-panel rounded-xl border border-border space-y-3">
          <label htmlFor="frame-type-select" className="block text-sm font-semibold text-fg">
            {t('setup.frame.typeLabel')}
          </label>
          <select
            id="frame-type-select"
            value={frameType}
            onChange={(e) => setFrameType(Number(e.target.value))}
            className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-lg border border-border focus:ring-2 focus:ring-primary focus:outline-none"
          >
            <option value={1}>X ({t('setup.frame.typeX')})</option>
            <option value={0}>Plus + ({t('setup.frame.typePlus')})</option>
            <option value={2}>V ({t('setup.frame.typeV')})</option>
            <option value={3}>H ({t('setup.frame.typeH')})</option>
          </select>
          <p className="text-xs text-fg-muted">
            {t('setup.frame.typeHint')} (FRAME_TYPE: {frameTypeParam?.value ?? t('common.noData')})
          </p>
        </div>
      </div>

      {/* Frame Visual Diagram */}
      <div className="p-6 bg-surface rounded-xl border border-border flex flex-col items-center justify-center">
        <h4 className="text-sm font-bold text-fg mb-4">
          {t('setup.frame.diagramTitle', {
            type: frameClass === 1 ? 'Quad' : frameClass === 2 ? 'Hexa' : 'Multirotor',
          })}
        </h4>

        <div className="w-64 h-64 relative flex items-center justify-center">
          {frameClass === 1 && frameType === 1 && (
            // Quad X diagram
            <svg viewBox="0 0 240 240" className="w-full h-full">
              {/* Drone body center */}
              <circle cx="120" cy="120" r="28" fill="#e2e8f0" stroke="#475569" strokeWidth="3" />
              {/* Forward arrow */}
              <polygon points="120,70 112,85 128,85" fill="#2563eb" />
              {/* Frame arms */}
              <line x1="50" y1="50" x2="190" y2="190" stroke="#64748b" strokeWidth="6" strokeLinecap="round" />
              <line x1="190" y1="50" x2="50" y2="190" stroke="#64748b" strokeWidth="6" strokeLinecap="round" />

              {/* Motor 3: Front-Left (CW) */}
              <circle cx="50" cy="50" r="22" fill="#dbeafe" stroke="#2563eb" strokeWidth="3" />
              <text x="50" y="55" textAnchor="middle" fontSize="14" fontWeight="bold" fill="#1e3a8a">3</text>
              <text x="50" y="24" textAnchor="middle" fontSize="11" fontWeight="600" fill="#2563eb">CW ↻</text>

              {/* Motor 1: Front-Right (CCW) */}
              <circle cx="190" cy="50" r="22" fill="#fee2e2" stroke="#dc2626" strokeWidth="3" />
              <text x="190" y="55" textAnchor="middle" fontSize="14" fontWeight="bold" fill="#7f1d1d">1</text>
              <text x="190" y="24" textAnchor="middle" fontSize="11" fontWeight="600" fill="#dc2626">CCW ↺</text>

              {/* Motor 2: Rear-Left (CCW) */}
              <circle cx="50" cy="190" r="22" fill="#fee2e2" stroke="#dc2626" strokeWidth="3" />
              <text x="50" y="195" textAnchor="middle" fontSize="14" fontWeight="bold" fill="#7f1d1d">2</text>
              <text x="50" y="226" textAnchor="middle" fontSize="11" fontWeight="600" fill="#dc2626">CCW ↺</text>

              {/* Motor 4: Rear-Right (CW) */}
              <circle cx="190" cy="190" r="22" fill="#dbeafe" stroke="#2563eb" strokeWidth="3" />
              <text x="190" y="195" textAnchor="middle" fontSize="14" fontWeight="bold" fill="#1e3a8a">4</text>
              <text x="190" y="226" textAnchor="middle" fontSize="11" fontWeight="600" fill="#2563eb">CW ↻</text>
            </svg>
          )}

          {frameClass === 1 && frameType === 0 && (
            // Quad Plus (+) diagram
            <svg viewBox="0 0 240 240" className="w-full h-full">
              <circle cx="120" cy="120" r="28" fill="#e2e8f0" stroke="#475569" strokeWidth="3" />
              <polygon points="120,70 112,85 128,85" fill="#2563eb" />
              <line x1="120" y1="35" x2="120" y2="205" stroke="#64748b" strokeWidth="6" strokeLinecap="round" />
              <line x1="35" y1="120" x2="205" y2="120" stroke="#64748b" strokeWidth="6" strokeLinecap="round" />

              {/* Motor 1: Front (CCW) */}
              <circle cx="120" cy="35" r="20" fill="#fee2e2" stroke="#dc2626" strokeWidth="3" />
              <text x="120" y="40" textAnchor="middle" fontSize="13" fontWeight="bold" fill="#7f1d1d">1</text>
              {/* Motor 2: Rear (CCW) */}
              <circle cx="120" cy="205" r="20" fill="#fee2e2" stroke="#dc2626" strokeWidth="3" />
              <text x="120" y="210" textAnchor="middle" fontSize="13" fontWeight="bold" fill="#7f1d1d">2</text>
              {/* Motor 3: Left (CW) */}
              <circle cx="35" cy="120" r="20" fill="#dbeafe" stroke="#2563eb" strokeWidth="3" />
              <text x="35" y="125" textAnchor="middle" fontSize="13" fontWeight="bold" fill="#1e3a8a">3</text>
              {/* Motor 4: Right (CW) */}
              <circle cx="205" cy="120" r="20" fill="#dbeafe" stroke="#2563eb" strokeWidth="3" />
              <text x="205" y="125" textAnchor="middle" fontSize="13" fontWeight="bold" fill="#1e3a8a">4</text>
            </svg>
          )}

          {(frameClass > 1 || (frameClass === 1 && frameType > 1)) && (
            // Generic / Hexa / Octa diagram
            <svg viewBox="0 0 240 240" className="w-full h-full">
              <circle cx="120" cy="120" r="32" fill="#e2e8f0" stroke="#475569" strokeWidth="3" />
              <polygon points="120,65 112,80 128,80" fill="#2563eb" />
              {/* 6 radial spokes */}
              {[0, 60, 120, 180, 240, 300].map((deg, i) => {
                const rad = ((deg - 90) * Math.PI) / 180
                const x = 120 + 80 * Math.cos(rad)
                const y = 120 + 80 * Math.sin(rad)
                return (
                  <g key={deg}>
                    <line x1="120" y1="120" x2={x} y2={y} stroke="#64748b" strokeWidth="5" />
                    <circle cx={x} cy={y} r="18" fill="#dbeafe" stroke="#2563eb" strokeWidth="2.5" />
                    <text x={x} y={y + 5} textAnchor="middle" fontSize="12" fontWeight="bold" fill="#1e3a8a">
                      {i + 1}
                    </text>
                  </g>
                )
              })}
            </svg>
          )}
        </div>

        <p className="text-xs text-fg-muted mt-3">
          {t('setup.frame.motorDirectionNote')}
        </p>
      </div>

      {/* Save Button */}
      <div className="flex items-center gap-3">
        <button
          type="button"
          onClick={handleSave}
          disabled={isWriting}
          className="min-h-[44px] px-6 py-2.5 bg-primary text-primary-fg font-semibold rounded-lg hover:bg-primary-hover active:scale-[0.98] transition-all flex items-center gap-2 disabled:opacity-50"
        >
          {isWriting ? (
            <>
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>{t('setup.frame.saving')}</span>
            </>
          ) : saveSuccess ? (
            <>
              <Check className="w-4 h-4 text-emerald-300" />
              <span>{t('setup.frame.saved')}</span>
            </>
          ) : (
            <span>{t('setup.frame.saveBtn')}</span>
          )}
        </button>

        {saveSuccess && (
          <span className="text-sm font-medium text-emerald-600 flex items-center gap-1.5">
            <Check className="w-4 h-4" />
            {t('setup.frame.savedMessage')}
          </span>
        )}
      </div>
    </div>
  )
}
