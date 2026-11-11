import { useMemo, useRef, useState } from 'react'
import { Copy, Download, Pause, Play, Search } from 'lucide-react'
import { useConnection, type StatusTextEntry } from '@/store/connection'
import { cn } from '@/lib/utils'

export interface StatusTextLogProps {
  hideTitle?: boolean
  framed?: boolean
}

type Filter = 'all' | 'crit' | 'warn' | 'info' | 'gcs'

const FILTERS: { id: Filter; label: string }[] = [
  { id: 'all', label: 'Tümü' },
  { id: 'crit', label: 'Kritik' },
  { id: 'warn', label: 'Uyarı' },
  { id: 'info', label: 'Bilgi' },
  { id: 'gcs', label: 'GCS' },
]

const clock = new Intl.DateTimeFormat('tr-TR', { hour: '2-digit', minute: '2-digit', second: '2-digit' })

function level(e: StatusTextEntry): Exclude<Filter, 'all'> {
  if (e.source === 'gcs') return 'gcs'
  if (e.severity <= 3) return 'crit'
  if (e.severity === 4) return 'warn'
  return 'info'
}

const BAR: Record<Exclude<Filter, 'all'>, string> = {
  crit: 'bg-danger-solid',
  warn: 'bg-warn',
  info: 'bg-transparent',
  gcs: 'bg-info',
}
const TEXT: Record<Exclude<Filter, 'all'>, string> = {
  crit: 'text-danger',
  warn: 'text-warn',
  info: 'text-fg',
  gcs: 'text-fg',
}
const NAME: Record<Exclude<Filter, 'all'>, string> = {
  crit: 'Kritik',
  warn: 'Uyarı',
  info: 'Bilgi',
  gcs: 'GCS',
}

function asText(list: StatusTextEntry[]): string {
  return list
    .slice()
    .reverse()
    .map((e) => `${clock.format(e.at)}\t${NAME[level(e)]}\t${e.text}`)
    .join('\n')
}

/**
 * Event log for engineers (Test profile): readable type (no monospace), newest first,
 * filter by level, search, pause (freeze the list while reading), copy and save as text.
 */
export function StatusTextLog({ hideTitle, framed }: StatusTextLogProps = {}) {
  const all = useConnection((s) => s.statusTexts)
  const [filter, setFilter] = useState<Filter>('all')
  const [query, setQuery] = useState('')
  const [frozen, setFrozen] = useState<StatusTextEntry[] | null>(null)
  const [copied, setCopied] = useState(false)
  const listRef = useRef<HTMLUListElement | null>(null)

  const source = frozen ?? all
  const shown = useMemo(() => {
    const q = query.trim().toLocaleLowerCase('tr-TR')
    return source.filter(
      (e) => (filter === 'all' || level(e) === filter) && (!q || e.text.toLocaleLowerCase('tr-TR').includes(q)),
    )
  }, [source, filter, query])

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(asText(shown))
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1500)
    } catch {
      // clipboard unavailable
    }
  }
  const save = () => {
    const blob = new Blob([asText(shown)], { type: 'text/plain;charset=utf-8' })
    const a = document.createElement('a')
    a.href = URL.createObjectURL(blob)
    a.download = `lunaruav-olaylar-${new Date().toISOString().replace(/[:.]/g, '-')}.txt`
    a.click()
    URL.revokeObjectURL(a.href)
  }

  const tool =
    'h-9 px-2.5 rounded-ctl text-meta flex items-center gap-1.5 border border-border bg-surface hover:bg-surface-2 text-fg cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info'

  return (
    <div
      data-testid="event-log"
      className={cn(
        'flex flex-col text-fg h-full w-full min-h-0',
        framed ? 'bg-transparent' : 'bg-surface border border-border rounded-ctl shadow-float',
      )}
    >
      {!hideTitle && (
        <div className="px-3 py-2 border-b border-border text-body font-semibold">Olay günlüğü</div>
      )}

      <div className="flex flex-wrap items-center gap-1.5 px-2 py-2 border-b border-border">
        <div role="radiogroup" aria-label="Seviye filtresi" className="flex gap-1">
          {FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              role="radio"
              aria-checked={filter === f.id}
              onClick={() => setFilter(f.id)}
              className={cn(
                'h-9 px-2.5 rounded-ctl text-meta font-medium border cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info',
                filter === f.id ? 'bg-info-bg text-info border-info' : 'bg-surface text-fg-muted border-border hover:text-fg',
              )}
            >
              {f.label}
            </button>
          ))}
        </div>
        <label className="relative flex-1 min-w-[140px]">
          <span className="sr-only">Mesajlarda ara</span>
          <Search className="w-4 h-4 text-fg-muted absolute left-2.5 top-1/2 -translate-y-1/2" aria-hidden="true" />
          <input
            type="search"
            name="log-search"
            autoComplete="off"
            spellCheck={false}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Ara… (ör. PreArm)"
            className="w-full h-9 pl-8 pr-2 rounded-ctl bg-surface-2 border border-border text-body text-fg placeholder:text-fg-muted focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
          />
        </label>
        <button
          type="button"
          className={tool}
          aria-pressed={frozen != null}
          title={frozen ? 'Akışı devam ettir' : 'Listeyi dondur (okurken kaymasın)'}
          onClick={() => setFrozen(frozen ? null : all)}
        >
          {frozen ? <Play className="w-4 h-4" aria-hidden="true" /> : <Pause className="w-4 h-4" aria-hidden="true" />}
          {frozen ? 'Devam' : 'Dondur'}
        </button>
        <button type="button" className={tool} onClick={() => void copy()} title="Görünen satırları kopyala">
          <Copy className="w-4 h-4" aria-hidden="true" />
          {copied ? 'Kopyalandı' : 'Kopyala'}
        </button>
        <button type="button" className={tool} onClick={save} title="Görünen satırları .txt olarak kaydet">
          <Download className="w-4 h-4" aria-hidden="true" />
          Kaydet
        </button>
      </div>

      {frozen && (
        <div className="px-3 py-1.5 text-meta text-info bg-info-bg border-b border-border">
          Liste donduruldu — {all.length - frozen.length > 0 ? `${all.length - frozen.length} yeni mesaj bekliyor` : 'yeni mesaj yok'}
        </div>
      )}

      <ul ref={listRef} className="flex-1 min-h-0 overflow-y-auto divide-y divide-border" aria-live="polite">
        {shown.length === 0 && (
          <li className="px-3 py-3 text-body text-fg-muted">{all.length === 0 ? 'Henüz mesaj yok' : 'Filtreye uyan mesaj yok'}</li>
        )}
        {shown.map((e) => {
          const lv = level(e)
          return (
            <li key={e.id} className="relative flex gap-3 px-3 py-2">
              <span className={cn('absolute left-0 top-1.5 bottom-1.5 w-[3px] rounded-r-sm', BAR[lv])} aria-hidden="true" />
              <span className="text-meta text-fg-muted tabular-nums pt-0.5 shrink-0 w-16">{clock.format(e.at)}</span>
              <span
                data-testid={lv === 'gcs' ? 'gcs-tag' : undefined}
                className={cn('text-meta font-medium pt-0.5 shrink-0 w-12', lv === 'info' ? 'text-fg-muted' : lv === 'gcs' ? 'text-info' : TEXT[lv])}
              >
                {NAME[lv]}
              </span>
              <span className={cn('flex-1 min-w-0 text-body break-words', TEXT[lv])}>{e.text}</span>
            </li>
          )
        })}
      </ul>
    </div>
  )
}
