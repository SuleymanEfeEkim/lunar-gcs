import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Check, Compass } from 'lucide-react'
import { cn } from '@/lib/utils'

/** Short Turkish explanation per ArduCopter mode (shown in the menu). */
const MODE_HINT: Record<string, string> = {
  GUIDED: 'GCS komutlarıyla uçar (Buraya git, kalkış)',
  LOITER: 'Konumu ve irtifayı GPS ile tutar',
  POSHOLD: 'Kumandayla uçar, bırakınca durur',
  ALT_HOLD: 'İrtifayı tutar, konumu tutmaz',
  AUTO: 'Yüklü görevi uçar',
  RTL: 'Eve döner ve iner',
  SMART_RTL: 'Geldiği yoldan eve döner',
  LAND: 'Bulunduğu yere iner',
  BRAKE: 'Hemen durur ve yerinde kalır',
  STABILIZE: 'Elle uçuş, sadece denge',
  ACRO: 'Elle akro uçuş (deneyimli pilot)',
  CIRCLE: 'Bir nokta etrafında döner',
  DRIFT: 'Uçak gibi yönlendirmeli elle uçuş',
  SPORT: 'Hıza dayalı elle uçuş',
  FLIP: 'Takla atar (tehlikeli)',
  AUTOTUNE: 'PID otomatik ayar uçuşu',
  THROW: 'Fırlatarak kalkış',
  GUIDED_NOGPS: 'GPS olmadan GCS kontrolü',
  FLOWHOLD: 'Optik akışla konum tutar',
  FOLLOW: 'Başka bir aracı takip eder',
  ZIGZAG: 'Zigzag tarama',
  SYSTEMID: 'Sistem tanılama (test)',
  AUTOROTATE: 'Helikopter otorotasyon',
  AUTO_RTL: 'Görev sonunda eve dönüş',
  TURTLE: 'Ters dönmüş aracı çevirir',
}

/** Most used modes first (QGC shows a short list too). */
const PRIMARY = ['GUIDED', 'LOITER', 'POSHOLD', 'ALT_HOLD', 'AUTO', 'RTL', 'SMART_RTL', 'LAND', 'BRAKE', 'STABILIZE']

/**
 * Themed flight-mode menu for the fly-tools strip (replaces the native <select>, whose system
 * popup was unreadable in the dark theme). Large rows, current mode marked, short explanation.
 * Selecting calls `onSelect` — the caller sends it through the existing command path.
 */
export function ModeMenu({
  modes,
  current,
  currentName,
  disabled,
  disabledReason,
  onSelect,
}: {
  modes: { id: number; name: string }[]
  current: number | null
  currentName: string
  disabled: boolean
  disabledReason?: string
  onSelect: (id: number) => void
}) {
  const [open, setOpen] = useState(false)
  const btn = useRef<HTMLButtonElement | null>(null)
  const pop = useRef<HTMLDivElement | null>(null)
  const [pos, setPos] = useState({ top: 0, left: 0 })

  useEffect(() => {
    if (!open) return
    const close = (e: MouseEvent) => {
      const t = e.target as Node
      if (!pop.current?.contains(t) && !btn.current?.contains(t)) setOpen(false)
    }
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    window.addEventListener('mousedown', close)
    window.addEventListener('keydown', esc)
    return () => {
      window.removeEventListener('mousedown', close)
      window.removeEventListener('keydown', esc)
    }
  }, [open])

  const toggle = () => {
    const r = btn.current?.getBoundingClientRect()
    if (r) {
      const height = Math.min(window.innerHeight - 16, 560)
      setPos({ top: Math.max(8, Math.min(r.top, window.innerHeight - height - 8)), left: r.right + 8 })
    }
    setOpen((o) => !o)
  }

  const primary = PRIMARY.map((n) => modes.find((m) => m.name === n)).filter((m): m is { id: number; name: string } => !!m)
  const others = modes.filter((m) => !PRIMARY.includes(m.name))

  const row = (m: { id: number; name: string }) => {
    const active = m.id === current
    return (
      <li key={m.id}>
        <button
          type="button"
          role="menuitemradio"
          aria-checked={active}
          data-testid={`mode-option-${m.id}`}
          onClick={() => {
            setOpen(false)
            if (!active) onSelect(m.id)
          }}
          className={cn(
            'w-full flex items-start gap-3 px-3 py-2 text-left cursor-pointer transition-colors',
            'focus:outline-none focus-visible:bg-surface-2',
            active ? 'bg-info-bg' : 'hover:bg-surface-2',
          )}
        >
          <Check className={cn('w-4 h-4 mt-0.5 shrink-0', active ? 'text-info' : 'opacity-0')} aria-hidden="true" />
          <span className="flex-1 min-w-0">
            <span className={cn('block text-body font-semibold', active ? 'text-info' : 'text-fg')}>{m.name}</span>
            {MODE_HINT[m.name] && <span className="block text-meta text-fg-muted">{MODE_HINT[m.name]}</span>}
          </span>
        </button>
      </li>
    )
  }

  return (
    <>
      <button
        ref={btn}
        type="button"
        data-testid="cmd-mode-select"
        disabled={disabled}
        title={disabled ? disabledReason : `Uçuş modu: ${currentName} — değiştirmek için tıklayın`}
        aria-label={`Uçuş modu: ${currentName}`}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={toggle}
        className={cn(
          'w-14 h-14 flex flex-col items-center justify-center gap-0.5 rounded-ctl border border-border bg-surface text-fg',
          'hover:bg-surface-2 cursor-pointer transition-colors disabled:opacity-45 disabled:cursor-not-allowed',
          'focus:outline-none focus-visible:ring-2 focus-visible:ring-info',
        )}
      >
        <Compass className="w-[22px] h-[22px] text-info" aria-hidden="true" />
        <span className="text-[11px] leading-tight font-semibold text-center truncate max-w-[52px] px-0.5">{currentName}</span>
      </button>
      {open &&
        createPortal(
          <div
            ref={pop}
            role="menu"
            aria-label="Uçuş modu seç"
            data-testid="mode-menu"
            style={{ position: 'fixed', top: pos.top, left: pos.left, width: 300, maxHeight: 'min(560px, calc(100vh - 16px))', zIndex: 60 }}
            className="bg-surface text-fg border border-border rounded-ctl shadow-float overflow-y-auto"
          >
            <div className="px-3 py-2 text-body font-semibold border-b border-border">Uçuş modu</div>
            <ul className="py-1">{primary.map(row)}</ul>
            {others.length > 0 && (
              <>
                <div className="px-3 py-1.5 text-meta text-fg-muted border-t border-border">Diğer modlar</div>
                <ul className="pb-1">{others.map(row)}</ul>
              </>
            )}
          </div>,
          document.body,
        )}
    </>
  )
}
