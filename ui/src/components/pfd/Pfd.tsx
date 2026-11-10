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
  const horizonCenterY = 110 + (pitchDeg ?? 0) * PITCH_PIXELS_PER_DEGREE

  // Pitch ladder ticks every 5° from -25° to +25°
  const pitchLadderAngles = [-25, -20, -15, -10, -5, 5, 10, 15, 20, 25]

  if (isCompact) {
    return (
      <div
        aria-label="Birincil Uçuş Göstergesi (PFD)"
        className="rounded-lg border border-[#1e2633] shadow-2xl bg-[#0c1015] p-2.5 text-white font-mono select-none shrink-0 flex flex-col gap-1.5 text-xs min-w-[280px]"
      >
        {/* Row 1: Heading, Attitude, Expand button */}
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <span className="text-[10px] font-bold text-[#ffbe2e]">HDG</span>
            <span className="font-bold text-white text-xs">{formattedHeading}</span>
          </div>
          <div className="flex items-center gap-2">
            {hasAttitudeData ? (
              <span className="text-[#8899aa] text-[11px] font-semibold">
                P: {pitchDeg! >= 0 ? '+' : ''}{pitchDeg!.toFixed(1)}° R: {rollDeg! >= 0 ? '+' : ''}{rollDeg!.toFixed(1)}°
              </span>
            ) : (
              <span className="text-white font-bold bg-[#2b313a] px-1.5 py-0.5 rounded text-[10px]">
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
            className="p-1 rounded hover:bg-white/10 text-[#ffbe2e] cursor-pointer ml-auto"
          >
            <Maximize2 className="w-3.5 h-3.5" aria-hidden="true" />
          </button>
        </div>

        {/* Row 2: Speed, Altitude, Arm & Mode */}
        <div className="flex items-center justify-between gap-3 text-[11px] pt-0.5 border-t border-white/10">
          <div className="flex items-center gap-1.5">
            <span className="text-[#8899aa] text-[10px]">SPD</span>
            <span className="font-bold text-white">
              {groundspeedMs != null ? groundspeedMs.toFixed(1) : '—'}
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            <span className="text-[#8899aa] text-[10px]">ALT</span>
            <span className="font-bold text-[#5ad17f]">
              {altRelM != null ? altRelM.toFixed(1) : '—'}
            </span>
          </div>
          <div className="flex items-center gap-2 ml-auto">
            <span
              className={
                armed === true
                  ? 'text-[#ff7a7a] font-bold'
                  : armed === false
                    ? 'text-[#5ad17f] font-bold'
                    : 'text-[#8899aa]'
              }
            >
              {`ARM: ${armed === true ? 'ARMED' : armed === false ? 'DISARMED' : '—'}`}
            </span>
            <span className="text-[#ffbe2e] font-bold">
              {`MODE: ${modeName ?? '—'}`}
            </span>
          </div>
        </div>
      </div>
    )
  }

  return (
    <div
      aria-label="Birincil Uçuş Göstergesi (PFD)"
      className="relative rounded-lg overflow-hidden border border-[#1e2633] shadow-2xl bg-[#0c1015] select-none shrink-0"
      style={{
        height: 'clamp(150px, 26vh, 240px)',
        aspectRatio: '16 / 11',
      }}
    >
      {windowHeight < 680 && (
        <button
          type="button"
          data-testid="pfd-collapse-button"
          onClick={() => setExpanded(false)}
          title="PFD'yi daralt"
          aria-label="PFD'yi daralt"
          className="absolute top-1 right-1 z-20 p-1 rounded bg-[#0c1015]/80 hover:bg-white/20 text-[#ffbe2e] cursor-pointer"
        >
          <Minimize2 className="w-3.5 h-3.5" aria-hidden="true" />
        </button>
      )}
      <svg
        viewBox="0 0 320 220"
        className="w-full h-full block font-mono"
        style={{ backgroundColor: '#0c1015' }}
      >
        <defs>
          {/* Clip path for the central attitude / horizon area */}
          <clipPath id="pfd-attitude-clip">
            <rect x="52" y="24" width="216" height="172" />
          </clipPath>
        </defs>

        {/* ====================================================================
            1. Top Heading Band (y: 0 to 24)
            ==================================================================== */}
        <g>
          <rect x="0" y="0" width="320" height="24" fill="#06090d" />
          <line x1="0" y1="24" x2="320" y2="24" stroke="rgba(255,255,255,0.12)" strokeWidth="1" />
          <text x="12" y="16" fill="#ffbe2e" fontSize="9" fontWeight="700">
            MAG HDG
          </text>
          {/* Boxed heading value in center */}
          <rect
            x="136"
            y="3"
            width="48"
            height="18"
            rx="3"
            fill="#0c1015"
            stroke="#ffbe2e"
            strokeWidth="1.2"
          />
          <text
            x="160"
            y="16"
            fill="#ffffff"
            fontSize="11"
            fontWeight="700"
            textAnchor="middle"
          >
            {formattedHeading}
          </text>
        </g>

        {/* ====================================================================
            2. Central Attitude Indicator Area (x: 52 to 268, y: 24 to 196)
            ==================================================================== */}
        {hasAttitudeData ? (
          <g clipPath="url(#pfd-attitude-clip)">
            {/* Horizon rotated by rollDeg around (160, 110) */}
            <g transform={`rotate(${-rollDeg!}, 160, 110)`}>
              {/* Sky */}
              <rect x="-100" y={horizonCenterY - 450} width="520" height="450" fill="#1b4975" />
              {/* Ground */}
              <rect x="-100" y={horizonCenterY} width="520" height="450" fill="#4a3421" />
              {/* Horizon Line */}
              <line
                x1="-100"
                y1={horizonCenterY}
                x2="420"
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
                      x1={isMajor ? 130 : 138}
                      y1={pitchY}
                      x2="152"
                      y2={pitchY}
                      stroke="#ffffff"
                      strokeWidth={isMajor ? 1.8 : 1.2}
                      strokeDasharray={isPositive ? undefined : '4,2'}
                    />
                    {isMajor && (
                      <line
                        x1="130"
                        y1={pitchY}
                        x2="130"
                        y2={isPositive ? pitchY + 4 : pitchY - 4}
                        stroke="#ffffff"
                        strokeWidth="1.8"
                      />
                    )}

                    {/* Right tick */}
                    <line
                      x1="168"
                      y1={pitchY}
                      x2={isMajor ? 190 : 182}
                      y2={pitchY}
                      stroke="#ffffff"
                      strokeWidth={isMajor ? 1.8 : 1.2}
                      strokeDasharray={isPositive ? undefined : '4,2'}
                    />
                    {isMajor && (
                      <line
                        x1="190"
                        y1={pitchY}
                        x2="190"
                        y2={isPositive ? pitchY + 4 : pitchY - 4}
                        stroke="#ffffff"
                        strokeWidth="1.8"
                      />
                    )}

                    {/* Degree text for major 10° intervals */}
                    {isMajor && (
                      <>
                        <text
                          x="126"
                          y={pitchY + 3}
                          fill="#ffffff"
                          fontSize="8"
                          fontWeight="700"
                          textAnchor="end"
                        >
                          {Math.abs(angle)}
                        </text>
                        <text
                          x="194"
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
            <g transform="translate(160, 30)">
              {/* Arc */}
              <path
                d="M -50,18 A 60,60 0 0,1 50,18"
                fill="none"
                stroke="rgba(255,255,255,0.6)"
                strokeWidth="1.2"
              />
              {/* Ticks at 0, 10, 20, 30, 45, 60 */}
              <line x1="0" y1="-2" x2="0" y2="4" stroke="#ffffff" strokeWidth="2" />
              <line x1="-18" y1="2" x2="-16" y2="7" stroke="#ffffff" strokeWidth="1.2" />
              <line x1="18" y1="2" x2="16" y2="7" stroke="#ffffff" strokeWidth="1.2" />
              <line x1="-34" y1="9" x2="-30" y2="13" stroke="#ffffff" strokeWidth="1.5" />
              <line x1="34" y1="9" x2="30" y2="13" stroke="#ffffff" strokeWidth="1.5" />
              <line x1="-48" y1="18" x2="-43" y2="21" stroke="#ffffff" strokeWidth="1.5" />
              <line x1="48" y1="18" x2="43" y2="21" stroke="#ffffff" strokeWidth="1.5" />

              {/* Roll pointer rotated by rollDeg */}
              <g transform={`rotate(${-rollDeg!}, 0, 32)`}>
                <polygon points="0,5 -4,11 4,11" fill="#ffbe2e" />
              </g>
            </g>

            {/* Fixed Aircraft Reference Symbol (Gull-wing reticle) at center (160, 110) */}
            <g transform="translate(160, 110)">
              <rect
                x="-42"
                y="-2"
                width="26"
                height="4"
                fill="#ffbe2e"
                stroke="#000000"
                strokeWidth="0.8"
              />
              <rect
                x="-18"
                y="0"
                width="4"
                height="8"
                fill="#ffbe2e"
                stroke="#000000"
                strokeWidth="0.8"
              />
              <rect
                x="16"
                y="-2"
                width="26"
                height="4"
                fill="#ffbe2e"
                stroke="#000000"
                strokeWidth="0.8"
              />
              <rect
                x="14"
                y="0"
                width="4"
                height="8"
                fill="#ffbe2e"
                stroke="#000000"
                strokeWidth="0.8"
              />
              <circle cx="0" cy="0" r="3" fill="#ffbe2e" stroke="#000000" strokeWidth="0.8" />
            </g>
          </g>
        ) : (
          /* Neutral grey background and "VERİ YOK" when roll or pitch is null */
          <g>
            <rect x="52" y="24" width="216" height="172" fill="#2b313a" />
            <text
              x="160"
              y="115"
              fill="#ffffff"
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
            3. Left Speed Tape (x: 0 to 52, y: 24 to 196)
            ==================================================================== */}
        <g>
          <rect
            x="0"
            y="24"
            width="52"
            height="172"
            fill="rgba(8, 12, 18, 0.78)"
            stroke="rgba(255,255,255,0.12)"
            strokeWidth="1"
          />
          <text x="26" y="36" fill="#8899aa" fontSize="8" fontWeight="700" textAnchor="middle">
            SPD m/s
          </text>

          {/* Speed graduations if known */}
          {groundspeedMs != null && (
            <g opacity="0.6">
              {[-6, -4, -2, 2, 4, 6].map((offset) => {
                const val = Math.max(0, Math.round(groundspeedMs + offset))
                const y = 110 - offset * 6
                if (y < 42 || y > 185) return null
                return (
                  <g key={offset}>
                    <line x1="44" y1={y} x2="52" y2={y} stroke="#ffffff" strokeWidth="1" />
                    <text x="40" y={y + 3} fill="#ffffff" fontSize="8" textAnchor="end">
                      {val}
                    </text>
                  </g>
                )
              })}
            </g>
          )}

          {/* Center Speed Readout Box */}
          <g transform="translate(0, 110)">
            <polygon points="46,0 52,-5 52,5" fill="#0c1015" stroke="#ffbe2e" strokeWidth="1.5" />
            <rect
              x="2"
              y="-11"
              width="46"
              height="22"
              rx="3"
              fill="#0c1015"
              stroke="#ffbe2e"
              strokeWidth="1.5"
            />
            <text
              x="25"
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
            4. Right Altitude Tape (x: 268 to 320, y: 24 to 196)
            ==================================================================== */}
        <g>
          <rect
            x="268"
            y="24"
            width="52"
            height="172"
            fill="rgba(8, 12, 18, 0.78)"
            stroke="rgba(255,255,255,0.12)"
            strokeWidth="1"
          />
          <text x="294" y="36" fill="#8899aa" fontSize="8" fontWeight="700" textAnchor="middle">
            ALT m
          </text>

          {/* Altitude graduations if known */}
          {altRelM != null && (
            <g opacity="0.6">
              {[-15, -10, -5, 5, 10, 15].map((offset) => {
                const val = Math.round(altRelM + offset)
                const y = 110 - offset * 4
                if (y < 42 || y > 185) return null
                return (
                  <g key={offset}>
                    <line x1="268" y1={y} x2="276" y2={y} stroke="#ffffff" strokeWidth="1" />
                    <text x="280" y={y + 3} fill="#ffffff" fontSize="8" textAnchor="start">
                      {val}
                    </text>
                  </g>
                )
              })}
            </g>
          )}

          {/* Center Altitude Readout Box */}
          <g transform="translate(268, 110)">
            <polygon points="6,0 0,-5 0,5" fill="#0c1015" stroke="#5ad17f" strokeWidth="1.5" />
            <rect
              x="4"
              y="-11"
              width="46"
              height="22"
              rx="3"
              fill="#0c1015"
              stroke="#5ad17f"
              strokeWidth="1.5"
            />
            <text
              x="27"
              y="4"
              fill="#ffffff"
              fontSize="11"
              fontWeight="700"
              textAnchor="middle"
            >
              {altRelM != null ? altRelM.toFixed(1) : '—'}
            </text>
          </g>

          {/* Small climb indicator near bottom of alt tape */}
          {climbMs != null && (
            <text
              x="294"
              y="186"
              fill={climbMs >= 0 ? '#5ad17f' : '#ff7a7a'}
              fontSize="8"
              fontWeight="700"
              textAnchor="middle"
            >
              {climbMs > 0 ? `+${climbMs.toFixed(1)}` : climbMs.toFixed(1)} m/s
            </text>
          )}
        </g>

        {/* ====================================================================
            5. Footer Row (y: 196 to 220)
            ==================================================================== */}
        <g>
          <rect x="0" y="196" width="320" height="24" fill="#080c10" />
          <line x1="0" y1="196" x2="320" y2="196" stroke="rgba(255,255,255,0.12)" strokeWidth="1" />

          {/* ARM State */}
          <text
            x="10"
            y="212"
            fill={armed === true ? '#ff7a7a' : armed === false ? '#5ad17f' : '#8899aa'}
            fontSize="9"
            fontWeight="700"
          >
            {`ARM: ${armed === true ? 'ARMED' : armed === false ? 'DISARMED' : '—'}`}
          </text>

          {/* Pitch & Roll readout if available */}
          {hasAttitudeData && (
            <text x="160" y="212" fill="#8899aa" fontSize="9" fontWeight="600" textAnchor="middle">
              {`P: ${pitchDeg! >= 0 ? '+' : ''}${pitchDeg!.toFixed(1)}°  R: ${rollDeg! >= 0 ? '+' : ''}${rollDeg!.toFixed(1)}°`}
            </text>
          )}

          {/* Flight Mode */}
          <text x="310" y="212" fill="#ffbe2e" fontSize="9" fontWeight="700" textAnchor="end">
            {`MODE: ${modeName ?? '—'}`}
          </text>
        </g>
      </svg>
    </div>
  )
}
