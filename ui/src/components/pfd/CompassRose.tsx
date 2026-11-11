import { cn } from '@/lib/utils'

export interface CompassRoseProps {
  headingDeg?: number | null
  homeBearingDeg?: number | null
  homeDistanceM?: number | null
  className?: string
}

export function CompassRose({
  headingDeg,
  homeBearingDeg,
  className,
}: CompassRoseProps) {
  const cx = 80
  const cy = 60
  const r = 46

  const hasHeading = headingDeg != null
  const hdg = hasHeading ? (((headingDeg % 360) + 360) % 360) : 0
  const formattedHeading = hasHeading
    ? `${Math.round(hdg).toString().padStart(3, '0')}°`
    : '—'

  // Generate 30° and 10° ticks around circle
  const ticks: { angle: number; isMajor: boolean; isCardinal: boolean }[] = []
  for (let a = 0; a < 360; a += 10) {
    const isCardinal = a % 90 === 0
    const isMajor = a % 30 === 0
    ticks.push({ angle: a, isMajor, isCardinal })
  }

  // Home direction relative to current heading
  const hasHome = homeBearingDeg != null && hasHeading
  const homeRelAngle = hasHome ? (homeBearingDeg - hdg) : 0

  return (
    <div
      data-testid="compass-rose"
      aria-label="Pusula ve Yön Göstergesi"
      className={cn(
        'relative w-full h-full rounded-ctl overflow-hidden border border-border bg-[#101418] select-none flex items-center justify-center',
        className,
      )}
    >
      <svg
        viewBox="0 0 160 120"
        className="w-full h-full block font-sans"
        preserveAspectRatio="xMidYMid meet"
      >
        {/* Background circle */}
        <circle
          cx={cx}
          cy={cy}
          r={r}
          fill="#12161b"
          stroke="rgba(255,255,255,0.14)"
          strokeWidth="1"
        />

        {/* Rotating Compass Card */}
        <g transform={`rotate(${-hdg}, ${cx}, ${cy})`}>
          {ticks.map(({ angle, isMajor, isCardinal }) => {
            const rad = (angle * Math.PI) / 180
            const innerR = isCardinal ? r - 6 : isMajor ? r - 5 : r - 2.5
            const x1 = cx + innerR * Math.sin(rad)
            const y1 = cy - innerR * Math.cos(rad)
            const x2 = cx + r * Math.sin(rad)
            const y2 = cy - r * Math.cos(rad)

            return (
              <line
                key={angle}
                x1={x1}
                y1={y1}
                x2={x2}
                y2={y2}
                stroke={isCardinal ? '#ffffff' : isMajor ? 'rgba(255,255,255,0.7)' : 'rgba(255,255,255,0.35)'}
                strokeWidth={isCardinal ? 1.5 : isMajor ? 1.2 : 0.8}
              />
            )
          })}

          {/* Cardinal Labels */}
          {/* N */}
          <text
            x={cx}
            y={cy - r + 13}
            fill="#4fa3ff"
            fontSize="10"
            fontWeight="700"
            textAnchor="middle"
          >
            N
          </text>
          {/* E */}
          <text
            x={cx + r - 9}
            y={cy + 3.5}
            fill="#e9edf0"
            fontSize="9"
            fontWeight="700"
            textAnchor="middle"
          >
            E
          </text>
          {/* S */}
          <text
            x={cx}
            y={cy + r - 4}
            fill="#e9edf0"
            fontSize="9"
            fontWeight="700"
            textAnchor="middle"
          >
            S
          </text>
          {/* W */}
          <text
            x={cx - r + 9}
            y={cy + 3.5}
            fill="#e9edf0"
            fontSize="9"
            fontWeight="700"
            textAnchor="middle"
          >
            W
          </text>
        </g>

        {/* Home Direction Pointer (Arrow pointing towards home) */}
        {hasHome && (
          <g
            data-testid="home-direction-arrow"
            transform={`rotate(${homeRelAngle}, ${cx}, ${cy})`}
          >
            <polygon
              points={`${cx},${cy - r - 4} ${cx - 4},${cy - r + 3} ${cx + 4},${cy - r + 3}`}
              fill="#f2b33d"
              stroke="#0e1114"
              strokeWidth="0.8"
            />
          </g>
        )}

        {/* Fixed Top Lubber Line / Pointer at 12 o'clock */}
        <polygon
          points={`${cx - 3.5},${cy - r - 3} ${cx + 3.5},${cy - r - 3} ${cx},${cy - r + 3}`}
          fill="#4fa3ff"
        />

        {/* Center Boxed Heading Readout */}
        <g transform={`translate(${cx}, ${cy})`}>
          <rect
            x="-20"
            y="-9"
            width="40"
            height="18"
            rx="3"
            fill="#0d1115"
            stroke="#2f363d"
            strokeWidth="1"
          />
          <text
            x="0"
            y="3.5"
            fill={hasHeading ? '#ffffff' : '#98a2ad'}
            fontSize="10"
            fontWeight="700"
            textAnchor="middle"
            className="tabular-nums"
          >
            {formattedHeading}
          </text>
        </g>
      </svg>
    </div>
  )
}
