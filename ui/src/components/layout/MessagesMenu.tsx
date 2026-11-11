import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Bell } from 'lucide-react'
import { useConnection } from '@/store/connection'
import { SecurityAlerts } from '@/components/fly/SecurityAlerts'
import { cn } from '@/lib/utils'

const time = new Intl.DateTimeFormat('tr-TR', { hour: '2-digit', minute: '2-digit', second: '2-digit' })

/** MAV_SEVERITY → readable level (0-3 danger, 4 warning, 5-7 info). */
function sevClass(sev: number): { bar: string; text: string; name: string } {
  if (sev <= 3) return { bar: 'bg-danger-solid', text: 'text-danger', name: 'Kritik' }
  if (sev === 4) return { bar: 'bg-warn', text: 'text-warn', name: 'Uyarı' }
  return { bar: 'bg-transparent', text: 'text-fg', name: 'Bilgi' }
}

/**
 * QGC-style messages indicator (DESIGN.md §8 rev 2): one bell in the toolbar; the popover lists
 * security alerts first, then vehicle messages and our own events — plain readable type, no
 * monospace, severity as a coloured bar. Replaces the permanent log panels.
 */
export function MessagesMenu() {
  const alerts = useConnection((s) => s.alerts)
  const texts = useConnection((s) => s.statusTexts)
  const [open, setOpen] = useState(false)
  const [seen, setSeen] = useState(0)
  const btn = useRef<HTMLButtonElement | null>(null)
  const pop = useRef<HTMLDivElement | null>(null)
  const [pos, setPos] = useState({ top: 0, right: 0 })

  const newest = texts[0]?.id ?? 0
  const unread = texts.filter((t) => t.id > seen).length
  const dangerCount = alerts.filter((a) => a.severity === 'danger').length
  const badge = alerts.length + unread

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
    if (r) setPos({ top: r.bottom + 6, right: Math.max(8, window.innerWidth - r.right) })
    if (!open) setSeen(newest)
    setOpen(!open)
  }

  return (
    <>
      <button
        ref={btn}
        type="button"
        data-testid="messages-button"
        title="Mesajlar ve uyarılar"
        aria-label={`Mesajlar ve uyarılar: ${badge}`}
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={toggle}
        className={cn(
          'relative flex items-center gap-2 h-10 px-2.5 rounded-ctl shrink-0 cursor-pointer transition-colors hover:bg-surface-2',
          'focus:outline-none focus-visible:ring-2 focus-visible:ring-info',
          dangerCount > 0 ? 'text-danger' : 'text-fg',
        )}
      >
        <Bell className="w-5 h-5" aria-hidden="true" />
        {badge > 0 && (
          <span
            data-testid="messages-count"
            className={cn(
              'min-w-5 h-5 px-1 rounded-badge text-meta font-semibold tabular-nums flex items-center justify-center',
              dangerCount > 0 ? 'bg-danger-solid text-white' : 'bg-info text-white',
            )}
          >
            {badge}
          </span>
        )}
      </button>
      {open &&
        createPortal(
          <div
            ref={pop}
            role="dialog"
            aria-label="Mesajlar ve uyarılar"
            data-testid="messages-popover"
            style={{ position: 'fixed', top: pos.top, right: pos.right, width: 440, zIndex: 60 }}
            className="bg-surface text-fg border border-border rounded-ctl shadow-float max-h-[75vh] flex flex-col"
          >
            <div className="px-4 py-2.5 border-b border-border text-body font-semibold">Güvenlik uyarıları</div>
            <div className="max-h-[30vh] overflow-y-auto">
              <SecurityAlerts framed hideTitle />
            </div>
            <div className="px-4 py-2.5 border-y border-border text-body font-semibold">Araç mesajları ve olaylar</div>
            <ul className="overflow-y-auto flex-1 divide-y divide-border" data-testid="messages-list">
              {texts.length === 0 && <li className="px-4 py-3 text-body text-fg-muted">Mesaj yok</li>}
              {texts.map((m) => {
                const s = sevClass(m.severity)
                return (
                  <li key={m.id} className="relative flex gap-3 px-4 py-2.5">
                    <span className={cn('absolute left-0 top-2 bottom-2 w-[3px] rounded-r-sm', s.bar)} aria-hidden="true" />
                    <span className="text-meta text-fg-muted tabular-nums pt-0.5 shrink-0">{time.format(m.at)}</span>
                    <span className="flex-1 min-w-0">
                      <span className={cn('text-body break-words', s.text)}>{m.text}</span>
                      <span className="block text-meta text-fg-muted">
                        {m.source === 'gcs' ? 'GCS' : 'Araç'} · {s.name}
                      </span>
                    </span>
                  </li>
                )
              })}
            </ul>
          </div>,
          document.body,
        )}
    </>
  )
}
