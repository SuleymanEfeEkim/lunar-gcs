import { useId } from 'react'
import { cn } from '@/lib/utils'

export interface AttitudeIndicatorProps {
  rollDeg?: number | null
  pitchDeg?: number | null
  className?: string
}

const PITCH_PIXELS_PER_DEGREE = 2.4
const PITCH_LADDER_ANGLES = [-20, -10, 10, 20]

export function AttitudeIndicator({ rollDeg, pitchDeg, className }: AttitudeIndicatorProps) {
  const clipId = useId()
  const hasAttitudeData = rollDeg != null && pitchDeg != null

  const cx = 80
  const cy = 60
  const horizonCenterY = cy + (pitchDeg ?? 0) * PITCH_PIXELS_PER_DEGREE
  const roll = rollDeg ?? 0

  return (
    <div
      data-testid="attitude-indicator"
      aria-label="Yapay Ufuk Göstergesi"
      className={cn(
        'relative w-full h-full rounded-ctl overflow-hidden border border-border bg-[#101418] select-none',
        className,
      )}
    >
      <svg
        viewBox="0 0 160 120"
        className="w-full h-full block font-sans"
        preserveAspectRatio="xMidYMid meet"
      >
        <defs>
          <clipPath id={clipId}>
            <rect x="0" y="0" width="160" height="120" rx="4" />
          </clipPath>
        </defs>

        {hasAttitudeData ? (
          <g clipPath={`url(#${clipId})`}>
            {/* Horizon rotated around center (cx, cy) */}
            <g transform={`rotate(${-roll}, ${cx}, ${cy})`}>
              {/* Sky (muted slate-blue) */}
              <rect x="-100" y={horizonCenterY - 300} width="360" height="300" fill="#1e3851" />
              {/* Ground (muted slate-brown) */}
              <rect x="-100" y={horizonCenterY} width="360" height="300" fill="#382f27" />
              {/* Horizon Line */}
              <line
                x1="-100"
                y1={horizonCenterY}
                x2="260"
                y2={horizonCenterY}
                stroke="#ffffff"
                strokeWidth="1.8"
              />

              {/* Pitch Ladder */}
              {PITCH_LADDER_ANGLES.map((angle) => {
                const pitchY = horizonCenterY - angle * PITCH_PIXELS_PER_DEGREE
                const isPositive = angle > 0
                return (
                  <g key={angle} opacity="0.95">
                    {/* Left tick */}
                    <line
                      x1="58"
                      y1={pitchY}
                      x2="74"
                      y2={pitchY}
                      stroke="#ffffff"
                      strokeWidth="1.5"
                      strokeDasharray={isPositive ? undefined : '3,2'}
                    />
                    <line
                      x1="58"
                      y1={pitchY}
                      x2="58"
                      y2={isPositive ? pitchY + 3 : pitchY - 3}
                      stroke="#ffffff"
                      strokeWidth="1.5"
                    />
                    {/* Right tick */}
                    <line
                      x1="86"
                      y1={pitchY}
                      x2="102"
                      y2={pitchY}
                      stroke="#ffffff"
                      strokeWidth="1.5"
                      strokeDasharray={isPositive ? undefined : '3,2'}
                    />
                    <line
                      x1="102"
                      y1={pitchY}
                      x2="102"
                      y2={isPositive ? pitchY + 3 : pitchY - 3}
                      stroke="#ffffff"
                      strokeWidth="1.5"
                    />
                    {/* Angle labels */}
                    <text
                      x="54"
                      y={pitchY + 3}
                      fill="#ffffff"
                      fontSize="8"
                      fontWeight="700"
                      textAnchor="end"
                    >
                      {Math.abs(angle)}
                    </text>
                    <text
                      x="106"
                      y={pitchY + 3}
                      fill="#ffffff"
                      fontSize="8"
                      fontWeight="700"
                      textAnchor="start"
                    >
                      {Math.abs(angle)}
                    </text>
                  </g>
                )
              })}
            </g>

            {/* Roll Scale Arc & Pointer */}
            <g transform="translate(80, 20)">
              <path
                d="M -36,12 A 42,42 0 0,1 36,12"
                fill="none"
                stroke="rgba(255,255,255,0.5)"
                strokeWidth="1"
              />
              <line x1="0" y1="-2" x2="0" y2="3" stroke="#ffffff" strokeWidth="1.8" />
              <line x1="-14" y1="1" x2="-12" y2="5" stroke="#ffffff" strokeWidth="1" />
              <line x1="14" y1="1" x2="12" y2="5" stroke="#ffffff" strokeWidth="1" />
              <line x1="-26" y1="6" x2="-23" y2="9" stroke="#ffffff" strokeWidth="1.2" />
              <line x1="26" y1="6" x2="23" y2="9" stroke="#ffffff" strokeWidth="1.2" />

              {/* Roll pointer */}
              <g transform={`rotate(${-roll}, 0, 24)`}>
                <polygon points="0,2 -3,7 3,7" fill="#4fa3ff" />
              </g>
            </g>

            {/* Fixed Aircraft Reticle Symbol at center (80, 60) */}
            <g transform="translate(80, 60)">
              <rect x="-30" y="-1.5" width="18" height="3" fill="#ffffff" stroke="#000000" strokeWidth="0.6" />
              <rect x="-14" y="0" width="3" height="6" fill="#ffffff" stroke="#000000" strokeWidth="0.6" />
              <rect x="12" y="-1.5" width="18" height="3" fill="#ffffff" stroke="#000000" strokeWidth="0.6" />
              <rect x="11" y="0" width="3" height="6" fill="#ffffff" stroke="#000000" strokeWidth="0.6" />
              <circle cx="0" cy="0" r="2.5" fill="#ffffff" stroke="#000000" strokeWidth="0.6" />
            </g>
          </g>
        ) : (
          <g>
            <rect width="160" height="120" fill="#1b2026" />
            <text
              x="80"
              y="64"
              fill="#98a2ad"
              fontSize="12"
              fontWeight="700"
              textAnchor="middle"
              letterSpacing="0.08em"
            >
              VERİ YOK
            </text>
          </g>
        )}
      </svg>
    </div>
  )
}
