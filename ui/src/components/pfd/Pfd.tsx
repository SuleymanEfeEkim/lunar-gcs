import { useEffect, useState } from 'react'
import { Maximize2, Minimize2 } from 'lucide-react'
import { useConnection } from '@/store/connection'

export interface PfdProps {
  rollDeg?: number | null
  pitchDeg?: number | null
  headingDeg?: number | null
  groundspeedMs?: number | null
  altRelM?: number | null
  climbMs?: number | null
  armed?: boolean | null
  modeName?: string | null
}

const PITCH_PIXELS_PER_DEGREE = 4
const HEADING_PIXELS_PER_DEGREE = 2.4

export function Pfd(props: PfdProps) {
  const telemetry = useConnection((s) => s.telemetry)

  const [windowHeight, setWindowHeight] = useState(() =>
    typeof window !== 'undefined' ? window.innerHeight : 800,
  )
  const [expanded, setExpanded] = useState<boolean | null>(null)

  useEffect(() => {
    const handleResize = () => setWindowHeight(window.innerHeight)
    window.addEventListener('resize', handleResize)
    return () => window.removeEventListener('resize', handleResize)
  }, [])

  const isCompact = expanded === null ? windowHeight < 680 : !expanded

  const rollDeg = props.rollDeg !== undefined ? props.rollDeg : (telemetry?.rollDeg ?? null)
  const pitchDeg = props.pitchDeg !== undefined ? props.pitchDeg : (telemetry?.pitchDeg ?? null)
  const headingDeg =
    props.headingDeg !== undefined
      ? props.headingDeg
      : (telemetry?.headingDeg ?? telemetry?.yawDeg ?? null)
  const groundspeedMs =
    props.groundspeedMs !== undefined ? props.groundspeedMs : (telemetry?.groundspeedMs ?? null)
  const altRelM = props.altRelM !== undefined ? props.altRelM : (telemetry?.altRelM ?? null)
  const climbMs = props.climbMs !== undefined ? props.climbMs : (telemetry?.climbMs ?? null)
  const armed = props.armed !== undefined ? props.armed : (telemetry?.armed ?? null)
  const modeName = props.modeName !== undefined ? props.modeName : (telemetry?.modeName ?? null)

  const hasAttitudeData = rollDeg != null && pitchDeg != null

  // Heading formatted: e.g. "087°"
  const formattedHeading =
    headingDeg != null
      ? `${Math.round(((headingDeg % 360) + 360) % 360).toString().padStart(3, '0')}°`
      : '—'

  // Horizon translation & pitch calculations
  const horizonCenterY = 131 + (pitchDeg ?? 0) * PITCH_PIXELS_PER_DEGREE

  // Pitch ladder ticks every 5° from -25° to +25°
  const pitchLadderAngles = [-25, -20, -15, -10, -5, 5, 10, 15, 20, 25]

  if (isCompact) {
    return (
      <div
        aria-label="Birincil Uçuş Göstergesi (PFD)"
        className="rounded-ctl border border-border shadow-float bg-surface p-2 text-fg font-mono select-none shrink-0 flex flex-col gap-1.5 text-xs min-w-[280px]"
      >
        {/* Row 1: Heading, Attitude, Expand button */}
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <span className="text-[10px] font-bold text-warn">HDG</span>
            <span className="font-bold text-fg text-xs">{formattedHeading}</span>
          </div>
          <div className="flex items-center gap-2">
            {hasAttitudeData ? (
              <span className="text-fg-muted text-[11px] font-semibold">
                P: {pitchDeg! >= 0 ? '+' : ''}{pitchDeg!.toFixed(1)}° R: {rollDeg! >= 0 ? '+' : ''}{rollDeg!.toFixed(1)}°
              </span>
            ) : (
              <span className="text-fg-muted font-bold bg-surface-2 px-1.5 py-0.5 rounded-badge text-[10px]">
                VERİ YOK
              </span>
            )}
          </div>
          <button
            type="button"
            data-testid="pfd-expand-button"
            onClick={() => setExpanded(true)}
            title="PFD'yi genişlet"
            aria-label="PFD'yi genişlet"
            className="p-1 rounded-ctl hover:bg-surface-2 text-fg-muted hover:text-fg cursor-pointer ml-auto"
          >
            <Maximize2 className="w-3.5 h-3.5" aria-hidden="true" />
          </button>
        </div>

        {/* Row 2: Speed, Altitude, Arm & Mode */}
        <div className="flex items-center justify-between gap-3 text-[11px] pt-0.5 border-t border-border">
          <div className="flex items-center gap-1.5">
            <span className="text-fg-muted text-[10px]">SPD</span>
            <span className="font-bold text-fg">
              {groundspeedMs != null ? groundspeedMs.toFixed(1) : '—'}
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            <span className="text-fg-muted text-[10px]">ALT</span>
            <span className="font-bold text-ok">
              {altRelM != null ? altRelM.toFixed(1) : '—'}
            </span>
          </div>
          <div className="flex items-center gap-2 ml-auto">
            <span
              className={
                armed === true
                  ? 'text-danger font-bold'
                  : armed === false
                    ? 'text-ok font-bold'
                    : 'text-fg-muted'
              }
            >
              {`ARM: ${armed === true ? 'ARMED' : armed === false ? 'DISARMED' : '—'}`}
            </span>
            <span className="text-warn font-bold">
              {`MODE: ${modeName ?? '—'}`}
            </span>
          </div>
        </div>
      </div>
    )
  }

  // Heading tape tick generation
  const hdgValue = headingDeg != null ? (((headingDeg % 360) + 360) % 360) : 0
  const headingTicks: { deg: number; relDeg: number; x: number; isMajor: boolean; label: string | null }[] = []
  for (let a = Math.floor(hdgValue - 50); a <= Math.ceil(hdgValue + 50); a++) {
    if (a % 10 === 0) {
      const norm = ((a % 360) + 360) % 360
      const rel = ((norm - hdgValue + 540) % 360) - 180
      const x = 180 + rel * HEADING_PIXELS_PER_DEGREE
      if (x >= 56 && x <= 304) {
        const isMajor = norm % 30 === 0
        let label: string | null = null
        if (isMajor) {
          if (norm === 0) label = 'N'
          else if (norm === 90) label = 'E'
          else if (norm === 180) label = 'S'
          else if (norm === 270) label = 'W'
          else label = norm < 100 ? `0${norm}` : String(norm)
        }
        headingTicks.push({ deg: norm, relDeg: rel, x, isMajor, label })
      }
    }
  }

  // Speed tape ticks (step 1 m/s minor, step 5 m/s major with label)
  const spdValue = groundspeedMs ?? 0
  const speedTicks: { val: number; y: number; isMajor: boolean }[] = []
  if (groundspeedMs != null) {
    const minSpd = Math.max(0, Math.floor(spdValue - 10))
    const maxSpd = Math.ceil(spdValue + 10)
    for (let v = minSpd; v <= maxSpd; v++) {
      const y = 131 - (v - spdValue) * 10
      if (y >= 48 && y <= 226) {
        speedTicks.push({ val: v, y, isMajor: v % 5 === 0 })
      }
    }
  }

  // Altitude tape ticks (step 5 m minor, step 10 m major with label)
  const altValue = altRelM ?? 0
  const altTicks: { val: number; y: number; isMajor: boolean }[] = []
  if (altRelM != null) {
    const minAlt = Math.floor((altValue - 25) / 5) * 5
    const maxAlt = Math.ceil((altValue + 25) / 5) * 5
    for (let v = minAlt; v <= maxAlt; v += 5) {
      const y = 131 - (v - altValue) * 4
      if (y >= 48 && y <= 226) {
        altTicks.push({ val: v, y, isMajor: v % 10 === 0 })
      }
    }
  }

  return (
    <div
      aria-label="Birincil Uçuş Göstergesi (PFD)"
      className="relative rounded-ctl overflow-hidden border border-border shadow-float select-none shrink-0"
      style={{
        height: 'clamp(180px, 28vh, 260px)',
        minWidth: 280,
        aspectRatio: '360 / 260',
        backgroundColor: '#101418',
      }}
    >
      {windowHeight < 680 && (
        <button
          type="button"
          data-testid="pfd-collapse-button"
          onClick={() => setExpanded(false)}
          title="PFD'yi daralt"
          aria-label="PFD'yi daralt"
          className="absolute top-1 right-1 z-20 p-1 rounded-ctl bg-surface/80 hover:bg-surface text-fg-muted hover:text-fg cursor-pointer"
        >
          <Minimize2 className="w-3.5 h-3.5" aria-hidden="true" />
        </button>
      )}

      <svg
        viewBox="0 0 360 260"
        className="w-full h-full block font-mono"
        style={{ backgroundColor: '#101418' }}
      >
        <defs>
          {/* Clip path for central attitude area (x: 56 to 304, y: 30 to 232) */}
          <clipPath id="pfd-attitude-clip">
            <rect x="56" y="30" width="248" height="202" />
          </clipPath>

          {/* Clip path for top heading tape */}
          <clipPath id="pfd-heading-clip">
            <rect x="56" y="0" width="248" height="30" />
          </clipPath>

          {/* Clip path for speed tape */}
          <clipPath id="pfd-speed-clip">
            <rect x="0" y="48" width="56" height="184" />
          </clipPath>

          {/* Clip path for altitude tape */}
          <clipPath id="pfd-alt-clip">
            <rect x="304" y="48" width="56" height="184" />
          </clipPath>
        </defs>

        {/* ====================================================================
            1. Central Attitude Area (x: 56 to 304, y: 30 to 232)
            ==================================================================== */}
        {hasAttitudeData ? (
          <g clipPath="url(#pfd-attitude-clip)">
            {/* Horizon rotated around center (180, 131) */}
            <g transform={`rotate(${-rollDeg!}, 180, 131)`}>
              {/* Sky (muted slate-blue) */}
              <rect x="-120" y={horizonCenterY - 450} width="600" height="450" fill="#1e3851" />
              {/* Ground (muted slate-brown) */}
              <rect x="-120" y={horizonCenterY} width="600" height="450" fill="#382f27" />
              {/* Horizon Line */}
              <line
                x1="-120"
                y1={horizonCenterY}
                x2="480"
                y2={horizonCenterY}
                stroke="#ffffff"
                strokeWidth="2"
              />

              {/* Pitch Ladder every 5° */}
              {pitchLadderAngles.map((angle) => {
                const pitchY = horizonCenterY - angle * PITCH_PIXELS_PER_DEGREE
                const isPositive = angle > 0
                const isMajor = Math.abs(angle) % 10 === 0

                return (
                  <g key={angle} opacity="0.95">
                    {/* Left tick */}
                    <line
                      x1={isMajor ? 148 : 156}
                      y1={pitchY}
                      x2="172"
                      y2={pitchY}
                      stroke="#ffffff"
                      strokeWidth={isMajor ? 1.8 : 1.2}
                      strokeDasharray={isPositive ? undefined : '4,2'}
                    />
                    {isMajor && (
                      <line
                        x1="148"
                        y1={pitchY}
                        x2="148"
                        y2={isPositive ? pitchY + 4 : pitchY - 4}
                        stroke="#ffffff"
                        strokeWidth="1.8"
                      />
                    )}

                    {/* Right tick */}
                    <line
                      x1="188"
                      y1={pitchY}
                      x2={isMajor ? 212 : 204}
                      y2={pitchY}
                      stroke="#ffffff"
                      strokeWidth={isMajor ? 1.8 : 1.2}
                      strokeDasharray={isPositive ? undefined : '4,2'}
                    />
                    {isMajor && (
                      <line
                        x1="212"
                        y1={pitchY}
                        x2="212"
                        y2={isPositive ? pitchY + 4 : pitchY - 4}
                        stroke="#ffffff"
                        strokeWidth="1.8"
                      />
                    )}

                    {/* Degree numbers for 10° intervals */}
                    {isMajor && (
                      <>
                        <text
                          x="144"
                          y={pitchY + 3}
                          fill="#ffffff"
                          fontSize="8"
                          fontWeight="700"
                          textAnchor="end"
                        >
                          {Math.abs(angle)}
                        </text>
                        <text
                          x="216"
                          y={pitchY + 3}
                          fill="#ffffff"
                          fontSize="8"
                          fontWeight="700"
                          textAnchor="start"
                        >
                          {Math.abs(angle)}
                        </text>
                      </>
                    )}
                  </g>
                )
              })}
            </g>

            {/* Roll Scale Arc & Pointer */}
            <g transform="translate(180, 44)">
              <path
                d="M -50,18 A 60,60 0 0,1 50,18"
                fill="none"
                stroke="rgba(255,255,255,0.6)"
                strokeWidth="1.2"
              />
              <line x1="0" y1="-2" x2="0" y2="4" stroke="#ffffff" strokeWidth="2" />
              <line x1="-18" y1="2" x2="-16" y2="7" stroke="#ffffff" strokeWidth="1.2" />
              <line x1="18" y1="2" x2="16" y2="7" stroke="#ffffff" strokeWidth="1.2" />
              <line x1="-34" y1="9" x2="-30" y2="13" stroke="#ffffff" strokeWidth="1.5" />
              <line x1="34" y1="9" x2="30" y2="13" stroke="#ffffff" strokeWidth="1.5" />
              <line x1="-48" y1="18" x2="-43" y2="21" stroke="#ffffff" strokeWidth="1.5" />
              <line x1="48" y1="18" x2="43" y2="21" stroke="#ffffff" strokeWidth="1.5" />

              {/* Roll pointer */}
              <g transform={`rotate(${-rollDeg!}, 0, 32)`}>
                <polygon points="0,5 -4,11 4,11" fill="#4fa3ff" />
              </g>
            </g>

            {/* Fixed Aircraft Reticle Symbol at center (180, 131) */}
            <g transform="translate(180, 131)">
              <rect x="-42" y="-2" width="26" height="4" fill="#ffffff" stroke="#000000" strokeWidth="0.8" />
              <rect x="-18" y="0" width="4" height="8" fill="#ffffff" stroke="#000000" strokeWidth="0.8" />
              <rect x="16" y="-2" width="26" height="4" fill="#ffffff" stroke="#000000" strokeWidth="0.8" />
              <rect x="14" y="0" width="4" height="8" fill="#ffffff" stroke="#000000" strokeWidth="0.8" />
              <circle cx="0" cy="0" r="3" fill="#ffffff" stroke="#000000" strokeWidth="0.8" />
            </g>
          </g>
        ) : (
          <g>
            <rect x="56" y="30" width="248" height="202" fill="#1b2026" />
            <text
              x="180"
              y="136"
              fill="#98a2ad"
              fontSize="14"
              fontWeight="700"
              textAnchor="middle"
              letterSpacing="0.08em"
            >
              VERİ YOK
            </text>
          </g>
        )}

        {/* ====================================================================
            2. Top Heading Tape (y: 0 to 30)
            ==================================================================== */}
        <g data-testid="pfd-heading-tape">
          <rect x="0" y="0" width="360" height="30" fill="#0d1115" />
          <line x1="0" y1="30" x2="360" y2="30" stroke="rgba(255,255,255,0.12)" strokeWidth="1" />
          <text x="12" y="19" fill="#98a2ad" fontSize="9" fontWeight="700">
            HDG
          </text>

          {/* Moving Heading Ticks */}
          <g clipPath="url(#pfd-heading-clip)">
            {headingTicks.map((t) => (
              <g key={t.deg}>
                <line
                  x1={t.x}
                  y1={t.isMajor ? 18 : 23}
                  x2={t.x}
                  y2={30}
                  stroke={t.isMajor ? '#ffffff' : 'rgba(255,255,255,0.45)'}
                  strokeWidth={t.isMajor ? 1.5 : 1}
                />
                {t.label && (
                  <text
                    x={t.x}
                    y={14}
                    fill={t.label === 'N' || t.label === 'E' || t.label === 'S' || t.label === 'W' ? '#4fa3ff' : '#e9edf0'}
                    fontSize="9"
                    fontWeight="700"
                    textAnchor="middle"
                  >
                    {t.label}
                  </text>
                )}
              </g>
            ))}
          </g>

          {/* Center Boxed Heading Readout (masks ticks beneath it) */}
          <g transform="translate(180, 0)">
            <rect
              x="-26"
              y="4"
              width="52"
              height="22"
              rx="3"
              fill="#0d1115"
              stroke="#4fa3ff"
              strokeWidth="1.5"
            />
            <polygon points="-4,26 4,26 0,29" fill="#4fa3ff" />
            <text
              x="0"
              y="19"
              fill="#ffffff"
              fontSize="11"
              fontWeight="700"
              textAnchor="middle"
            >
              {formattedHeading}
            </text>
          </g>
        </g>

        {/* ====================================================================
            3. Left Speed Tape (x: 0 to 56, y: 30 to 232)
            ==================================================================== */}
        <g>
          <rect
            x="0"
            y="30"
            width="56"
            height="202"
            fill="rgba(10, 14, 20, 0.88)"
            stroke="rgba(255,255,255,0.12)"
            strokeWidth="1"
          />
          <text x="28" y="44" fill="#98a2ad" fontSize="8" fontWeight="700" textAnchor="middle">
            SPD m/s
          </text>

          {/* Graduations with fixed spacing */}
          <g clipPath="url(#pfd-speed-clip)">
            {speedTicks.map((t) => (
              <g key={t.val}>
                <line
                  x1={t.isMajor ? 46 : 50}
                  y1={t.y}
                  x2="56"
                  y2={t.y}
                  stroke={t.isMajor ? '#ffffff' : 'rgba(255,255,255,0.45)'}
                  strokeWidth={t.isMajor ? 1.5 : 1}
                />
                {t.isMajor && (
                  <text x="42" y={t.y + 3} fill="#ffffff" fontSize="8" fontWeight="600" textAnchor="end">
                    {t.val}
                  </text>
                )}
              </g>
            ))}
          </g>

          {/* Center Speed Readout Box (drawn above tape, solid fill masks ticks under it) */}
          <g transform="translate(0, 131)">
            <polygon points="49,0 56,-6 56,6" fill="#0d1115" stroke="#4fa3ff" strokeWidth="1.5" />
            <rect
              x="2"
              y="-12"
              width="48"
              height="24"
              rx="3"
              fill="#0d1115"
              stroke="#4fa3ff"
              strokeWidth="1.5"
            />
            <text
              x="26"
              y="4"
              fill="#ffffff"
              fontSize="11"
              fontWeight="700"
              textAnchor="middle"
            >
              {groundspeedMs != null ? groundspeedMs.toFixed(1) : '—'}
            </text>
          </g>
        </g>

        {/* ====================================================================
            4. Right Altitude Tape (x: 304 to 360, y: 30 to 232)
            ==================================================================== */}
        <g>
          <rect
            x="304"
            y="30"
            width="56"
            height="202"
            fill="rgba(10, 14, 20, 0.88)"
            stroke="rgba(255,255,255,0.12)"
            strokeWidth="1"
          />
          <text x="332" y="44" fill="#98a2ad" fontSize="8" fontWeight="700" textAnchor="middle">
            ALT m
          </text>

          {/* Graduations with fixed spacing */}
          <g clipPath="url(#pfd-alt-clip)">
            {altTicks.map((t) => (
              <g key={t.val}>
                <line
                  x1="304"
                  y1={t.y}
                  x2={t.isMajor ? 314 : 310}
                  y2={t.y}
                  stroke={t.isMajor ? '#ffffff' : 'rgba(255,255,255,0.45)'}
                  strokeWidth={t.isMajor ? 1.5 : 1}
                />
                {t.isMajor && (
                  <text x="318" y={t.y + 3} fill="#ffffff" fontSize="8" fontWeight="600" textAnchor="start">
                    {t.val}
                  </text>
                )}
              </g>
            ))}
          </g>

          {/* Center Altitude Readout Box (drawn above tape, solid fill masks ticks under it) */}
          <g transform="translate(304, 131)">
            <polygon points="7,0 0,-6 0,6" fill="#0d1115" stroke="#3dcb6c" strokeWidth="1.5" />
            <rect
              x="6"
              y="-12"
              width="48"
              height="24"
              rx="3"
              fill="#0d1115"
              stroke="#3dcb6c"
              strokeWidth="1.5"
            />
            <text
              x="30"
              y="4"
              fill="#ffffff"
              fontSize="11"
              fontWeight="700"
              textAnchor="middle"
            >
              {altRelM != null ? altRelM.toFixed(1) : '—'}
            </text>
          </g>

          {/* Climb rate readout near bottom of alt tape */}
          {climbMs != null && (
            <text
              x="332"
              y="222"
              fill={climbMs >= 0 ? '#3dcb6c' : '#ff5a5f'}
              fontSize="8"
              fontWeight="700"
              textAnchor="middle"
            >
              {climbMs > 0 ? `+${climbMs.toFixed(1)}` : climbMs.toFixed(1)} m/s
            </text>
          )}
        </g>

        {/* ====================================================================
            5. Footer Status Bar (y: 232 to 260)
            ==================================================================== */}
        <g>
          <rect x="0" y="232" width="360" height="28" fill="#0a0d10" />
          <line x1="0" y1="232" x2="360" y2="232" stroke="rgba(255,255,255,0.12)" strokeWidth="1" />

          {/* ARM State */}
          <text
            x="12"
            y="250"
            fill={armed === true ? '#ff5a5f' : armed === false ? '#3dcb6c' : '#98a2ad'}
            fontSize="9"
            fontWeight="700"
          >
            {`ARM: ${armed === true ? 'ARMED' : armed === false ? 'DISARMED' : '—'}`}
          </text>

          {/* Pitch & Roll readout */}
          {hasAttitudeData && (
            <text x="180" y="250" fill="#98a2ad" fontSize="9" fontWeight="600" textAnchor="middle">
              {`P: ${pitchDeg! >= 0 ? '+' : ''}${pitchDeg!.toFixed(1)}°  R: ${rollDeg! >= 0 ? '+' : ''}${rollDeg!.toFixed(1)}°`}
            </text>
          )}

          {/* Flight Mode */}
          <text x="348" y="250" fill="#f2b33d" fontSize="9" fontWeight="700" textAnchor="end">
            {`MODE: ${modeName ?? '—'}`}
          </text>
        </g>
      </svg>
    </div>
  )
}
