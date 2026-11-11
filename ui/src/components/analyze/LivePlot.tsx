import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Play, Pause, RotateCcw } from 'lucide-react'
import { useConnection } from '@/store/connection'

type FieldKey = 'alt' | 'speed' | 'climb' | 'roll' | 'pitch' | 'battery' | 'loss'

interface FieldConfig {
  key: FieldKey
  labelTr: string
  labelEn: string
  unit: string
  color: string
}

const ALL_FIELDS: FieldConfig[] = [
  { key: 'alt', labelTr: 'İrtifa', labelEn: 'Altitude', unit: 'm', color: '#0284c7' },
  { key: 'speed', labelTr: 'Yer Hızı', labelEn: 'Speed', unit: 'm/s', color: '#10b981' },
  { key: 'climb', labelTr: 'Tırmanma', labelEn: 'Climb', unit: 'm/s', color: '#f59e0b' },
  { key: 'roll', labelTr: 'Roll', labelEn: 'Roll', unit: '°', color: '#8b5cf6' },
  { key: 'pitch', labelTr: 'Pitch', labelEn: 'Pitch', unit: '°', color: '#ec4899' },
  { key: 'battery', labelTr: 'Batarya', labelEn: 'Battery', unit: 'V', color: '#ef4444' },
  { key: 'loss', labelTr: 'Paket Kaybı', labelEn: 'Loss', unit: '%', color: '#f97316' },
]

interface DataPoint {
  t: number
  alt: number | null
  speed: number | null
  climb: number | null
  roll: number | null
  pitch: number | null
  battery: number | null
  loss: number | null
}

export function LivePlot() {
  const { t, i18n } = useTranslation()
  const isTr = (i18n.resolvedLanguage ?? i18n.language ?? 'tr').startsWith('tr')


  const [selectedKeys, setSelectedKeys] = useState<FieldKey[]>(['alt', 'speed'])
  const [isPaused, setIsPaused] = useState(false)
  const [dataPoints, setDataPoints] = useState<DataPoint[]>([])

  // Record history at 5 Hz (200 ms) up to 300 points (60 seconds)
  useEffect(() => {
    if (isPaused) return

    const timer = setInterval(() => {
      const state = useConnection.getState()
      const tel = state.telemetry
      const st = state.stats

      const newPoint: DataPoint = {
        t: Date.now(),
        alt: tel?.altRelM ?? null,
        speed: tel?.groundspeedMs ?? null,
        climb: tel?.climbMs ?? null,
        roll: tel?.rollDeg ?? null,
        pitch: tel?.pitchDeg ?? null,
        battery: tel?.batteryVoltageV ?? null,
        loss: st?.lossPercent ?? null,
      }

      setDataPoints((prev) => {
        const next = [...prev, newPoint]
        if (next.length > 300) {
          return next.slice(next.length - 300)
        }
        return next
      })
    }, 200)

    return () => clearInterval(timer)
  }, [isPaused])

  const toggleField = (key: FieldKey) => {
    if (selectedKeys.includes(key)) {
      if (selectedKeys.length > 1) {
        setSelectedKeys(selectedKeys.filter((k) => k !== key))
      }
    } else {
      if (selectedKeys.length < 4) {
        setSelectedKeys([...selectedKeys, key])
      }
    }
  }

  const handleClear = () => {
    setDataPoints([])
  }

  // Calculate scales for SVG rendering
  const width = 860
  const height = 360
  const paddingLeft = 60
  const paddingRight = 20
  const paddingTop = 20
  const paddingBottom = 40
  const plotWidth = width - paddingLeft - paddingRight
  const plotHeight = height - paddingTop - paddingBottom

  // Find min and max values across all selected keys
  let valMin = Infinity
  let valMax = -Infinity

  for (const p of dataPoints) {
    for (const k of selectedKeys) {
      const v = p[k]
      if (v != null && !Number.isNaN(v)) {
        if (v < valMin) valMin = v
        if (v > valMax) valMax = v
      }
    }
  }

  if (valMin === Infinity || valMax === -Infinity) {
    valMin = 0
    valMax = 100
  } else if (valMin === valMax) {
    valMin -= 1
    valMax += 1
  } else {
    // Add 10% headroom
    const range = valMax - valMin
    valMin -= range * 0.05
    valMax += range * 0.05
  }

  const maxPoints = 300
  const getX = (index: number, total: number) => {
    if (total <= 1) return paddingLeft + plotWidth
    return paddingLeft + (index / (maxPoints - 1)) * plotWidth
  }

  const getY = (val: number) => {
    const clamped = Math.max(valMin, Math.min(valMax, val))
    const ratio = (clamped - valMin) / (valMax - valMin)
    return paddingTop + plotHeight - ratio * plotHeight
  }

  // Generate SVG path for a key
  const generatePath = (key: FieldKey): string => {
    const pointsCount = dataPoints.length
    if (pointsCount === 0) return ''

    // Align right to the latest received point
    const startIndex = maxPoints - pointsCount
    let d = ''
    let isDrawing = false

    dataPoints.forEach((point, i) => {
      const v = point[key]
      const x = getX(startIndex + i, maxPoints)

      if (v != null && !Number.isNaN(v)) {
        const y = getY(v)
        if (!isDrawing) {
          d += `M ${x.toFixed(1)} ${y.toFixed(1)} `
          isDrawing = true
        } else {
          d += `L ${x.toFixed(1)} ${y.toFixed(1)} `
        }
      } else {
        isDrawing = false
      }
    })

    return d
  }

  // Current live value for a field
  const getLiveValue = (key: FieldKey): string => {
    const last = dataPoints[dataPoints.length - 1]
    if (!last) return '—'
    const v = last[key]
    if (v == null || Number.isNaN(v)) return '—'
    return v.toFixed(1)
  }

  // Y-axis grid ticks (5 horizontal lines)
  const yTicks = [0, 0.25, 0.5, 0.75, 1.0].map((ratio) => {
    const val = valMin + ratio * (valMax - valMin)
    const y = paddingTop + plotHeight - ratio * plotHeight
    return { val, y }
  })

  // X-axis time marks (-60s, -45s, -30s, -15s, 0s)
  const xTicks = [
    { label: '-60s', x: paddingLeft },
    { label: '-45s', x: paddingLeft + plotWidth * 0.25 },
    { label: '-30s', x: paddingLeft + plotWidth * 0.5 },
    { label: '-15s', x: paddingLeft + plotWidth * 0.75 },
    { label: '0s (Şimdi)', x: paddingLeft + plotWidth },
  ]

  return (
    <div className="space-y-4 flex flex-col h-full min-h-0">
      {/* Field selection checkboxes */}
      <div className="bg-surface border border-border p-4 rounded-xl shadow-xs space-y-3 shrink-0">
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div>
            <h3 className="text-sm font-bold text-fg">{t('analyze.plot.title')}</h3>
            <p className="text-xs text-fg-muted">{t('analyze.plot.selectPrompt')}</p>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setIsPaused(!isPaused)}
              className="min-h-touch px-3 py-1.5 rounded-lg border border-border bg-surface text-xs font-semibold text-fg hover:bg-surface-2 flex items-center gap-1.5 cursor-pointer transition-colors shadow-xs"
            >
              {isPaused ? <Play className="w-3.5 h-3.5 text-ok" /> : <Pause className="w-3.5 h-3.5 text-amber-500" />}
              <span>{isPaused ? t('analyze.plot.resume') : t('analyze.plot.pause')}</span>
            </button>
            <button
              type="button"
              onClick={handleClear}
              className="min-h-touch px-3 py-1.5 rounded-lg border border-border bg-surface text-xs font-semibold text-fg-muted hover:text-fg hover:bg-surface-2 flex items-center gap-1.5 cursor-pointer transition-colors shadow-xs"
            >
              <RotateCcw className="w-3.5 h-3.5" />
              <span>{t('analyze.plot.clear')}</span>
            </button>
          </div>
        </div>

        {/* Pill buttons for fields */}
        <div className="flex flex-wrap items-center gap-2 pt-1">
          {ALL_FIELDS.map((f) => {
            const isSelected = selectedKeys.includes(f.key)
            const label = isTr ? f.labelTr : f.labelEn
            const live = getLiveValue(f.key)

            return (
              <button
                key={f.key}
                type="button"
                onClick={() => toggleField(f.key)}
                className={`min-h-touch px-3 py-1.5 rounded-lg text-xs font-semibold border flex items-center gap-2 transition-all cursor-pointer ${
                  isSelected
                    ? 'border-transparent shadow-xs text-white'
                    : 'bg-surface border-border text-fg-muted hover:border-fg-muted/50'
                }`}
                style={{ backgroundColor: isSelected ? f.color : undefined }}
              >
                <span
                  className="w-2.5 h-2.5 rounded-full"
                  style={{ backgroundColor: isSelected ? '#ffffff' : f.color }}
                />
                <span>{label}</span>
                <span className={`font-mono text-[11px] px-1.5 py-0.2 rounded ${isSelected ? 'bg-black/20' : 'bg-surface-2 text-fg font-bold'}`}>
                  {live} {f.unit}
                </span>
              </button>
            )
          })}
        </div>
      </div>

      {/* SVG Chart Container */}
      <div className="flex-1 min-h-[300px] bg-surface border border-border rounded-xl p-3 flex flex-col shadow-xs overflow-hidden">
        <svg
          viewBox={`0 0 ${width} ${height}`}
          className="w-full h-full select-none"
          preserveAspectRatio="none"
        >
          {/* Background grid */}
          <rect
            x={paddingLeft}
            y={paddingTop}
            width={plotWidth}
            height={plotHeight}
            fill="var(--color-bg)"
            className="opacity-50"
          />

          {/* Horizontal grid lines and Y labels */}
          {yTicks.map((tick, i) => (
            <g key={i}>
              <line
                x1={paddingLeft}
                y1={tick.y}
                x2={paddingLeft + plotWidth}
                y2={tick.y}
                stroke="var(--color-border)"
                strokeDasharray="4 4"
                strokeWidth="1"
              />
              <text
                x={paddingLeft - 8}
                y={tick.y + 4}
                textAnchor="end"
                className="fill-fg-muted font-mono text-[10px]"
              >
                {tick.val.toFixed(1)}
              </text>
            </g>
          ))}

          {/* Vertical grid lines and X labels */}
          {xTicks.map((tick, i) => (
            <g key={i}>
              <line
                x1={tick.x}
                y1={paddingTop}
                x2={tick.x}
                y2={paddingTop + plotHeight}
                stroke="var(--color-border)"
                strokeDasharray="4 4"
                strokeWidth="1"
              />
              <text
                x={tick.x}
                y={paddingTop + plotHeight + 18}
                textAnchor="middle"
                className="fill-fg-muted font-mono text-[10px]"
              >
                {tick.label}
              </text>
            </g>
          ))}

          {/* Plot Series Lines */}
          {selectedKeys.map((k) => {
            const conf = ALL_FIELDS.find((f) => f.key === k)
            if (!conf) return null
            const pathData = generatePath(k)

            return (
              <path
                key={k}
                d={pathData}
                fill="none"
                stroke={conf.color}
                strokeWidth="2.5"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            )
          })}
        </svg>
      </div>
    </div>
  )
}
