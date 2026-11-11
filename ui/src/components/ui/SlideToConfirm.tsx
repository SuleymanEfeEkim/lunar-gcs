import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react'
import { ChevronsRight } from 'lucide-react'
import { cn } from '@/lib/utils'

/** Fraction of the track the handle must reach to confirm. */
const CONFIRM_AT = 0.95
/** Keyboard alternative: hold Enter/Space this long. */
export const HOLD_MS = 1500
const HANDLE = 44

/**
 * DESIGN.md §8 — slide to confirm (arm, motor test, firmware, calibration save, mission start).
 * Pointer: drag the handle to the end. Keyboard: focus and hold Enter or Space for 1.5 s.
 * Releasing early resets. `tone="danger"` only for the final destructive confirmation.
 */
export function SlideToConfirm({
  label,
  onConfirm,
  disabled = false,
  tone = 'info',
  'data-testid': testId = 'slide-to-confirm',
}: {
  label: string
  onConfirm: () => void
  disabled?: boolean
  tone?: 'info' | 'danger'
  'data-testid'?: string
}) {
  const trackRef = useRef<HTMLDivElement | null>(null)
  const [progress, setProgress] = useState(0)
  const [dragging, setDragging] = useState(false)
  const [holding, setHolding] = useState(false)
  const [done, setDone] = useState(false)

  const fire = useCallback(() => {
    setDone((wasDone) => {
      if (!wasDone) onConfirm()
      return true
    })
    setProgress(1)
  }, [onConfirm])

  // Keyboard hold: progress grows while Enter/Space is held.
  useEffect(() => {
    if (!holding || done) return
    let id = 0
    const start = performance.now()
    const step = () => {
      const p = Math.min(1, (performance.now() - start) / HOLD_MS)
      setProgress(p)
      if (p >= 1) {
        setHolding(false)
        fire()
        return
      }
      id = requestAnimationFrame(step)
    }
    id = requestAnimationFrame(step)
    return () => cancelAnimationFrame(id)
  }, [holding, done, fire])

  const reset = () => {
    if (!done) setProgress(0)
  }

  const fromPointer = (clientX: number) => {
    const track = trackRef.current
    if (!track) return 0
    const r = track.getBoundingClientRect()
    return Math.min(1, Math.max(0, (clientX - r.left - HANDLE / 2) / Math.max(1, r.width - HANDLE)))
  }

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (disabled || done) return
    e.currentTarget.setPointerCapture?.(e.pointerId)
    setDragging(true)
  }
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!dragging) return
    const p = fromPointer(e.clientX)
    setProgress(p)
    if (p >= CONFIRM_AT) {
      setDragging(false)
      fire()
    }
  }
  const onPointerUp = () => {
    setDragging(false)
    reset()
  }

  const isKey = (k: string) => k === 'Enter' || k === ' '
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (disabled || done || !isKey(e.key)) return
    e.preventDefault()
    if (!e.repeat) setHolding(true)
  }
  const onKeyUp = (e: KeyboardEvent<HTMLDivElement>) => {
    if (!isKey(e.key)) return
    setHolding(false)
    reset()
  }

  const fill = tone === 'danger' ? 'bg-danger-solid' : 'bg-info'
  return (
    <div
      ref={trackRef}
      role="slider"
      tabIndex={disabled ? -1 : 0}
      aria-label={`${label} (kaydırın veya Enter'a 1,5 sn basılı tutun)`}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(progress * 100)}
      aria-disabled={disabled || undefined}
      data-testid={testId}
      data-done={done || undefined}
      onKeyDown={onKeyDown}
      onKeyUp={onKeyUp}
      onBlur={() => {
        setHolding(false)
        reset()
      }}
      className={cn(
        'relative h-11 w-full rounded-ctl border border-border bg-surface-2 overflow-hidden select-none touch-none',
        'focus:outline-none focus-visible:ring-2 focus-visible:ring-info',
        disabled && 'opacity-45 cursor-not-allowed',
      )}
    >
      <div
        className={cn('absolute inset-y-0 left-0', fill)}
        style={{ width: `calc(${progress} * (100% - ${HANDLE}px) + ${HANDLE}px)` }}
      />
      <span
        className={cn(
          'absolute inset-0 flex items-center justify-center text-control font-medium pointer-events-none',
          progress > 0.5 ? 'text-white' : 'text-fg-muted',
        )}
      >
        {label}
      </span>
      <div
        data-testid={`${testId}-handle`}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        className={cn(
          'absolute top-0 bottom-0 w-11 flex items-center justify-center rounded-ctl border border-border bg-surface text-fg',
          disabled ? 'cursor-not-allowed' : 'cursor-grab active:cursor-grabbing',
        )}
        style={{ left: `calc(${progress} * (100% - ${HANDLE}px))` }}
        aria-hidden="true"
      >
        <ChevronsRight className="w-4 h-4" />
      </div>
    </div>
  )
}
