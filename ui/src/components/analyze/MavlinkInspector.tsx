import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { Activity, Check, Copy, Search, X } from 'lucide-react'
import { getInspectorStats, type MessageRateStat } from '@/lib/analyze'

export function MavlinkInspector() {
  const { t } = useTranslation()
  const [stats, setStats] = useState<MessageRateStat[]>([])
  const [filter, setFilter] = useState('')
  const [selectedMsg, setSelectedMsg] = useState<MessageRateStat | null>(null)
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    let mounted = true
    const poll = async () => {
      try {
        const res = await getInspectorStats()
        if (mounted) {
          setStats(res)
        }
      } catch {
        // ignore
      }
    }

    void poll()
    const timer = setInterval(() => {
      void poll()
    }, 500)

    return () => {
      mounted = false
      clearInterval(timer)
    }
  }, [])

  const filteredStats = stats.filter((s) => {
    const q = filter.trim().toLowerCase()
    if (!q) return true
    return s.name.toLowerCase().includes(q) || String(s.messageId).includes(q)
  })

  const formatAge = (ms: number): string => {
    if (ms < 1000) return `${ms} ms`
    if (ms < 60000) return `${(ms / 1000).toFixed(1)} s`
    return `${Math.round(ms / 60000)} m`
  }

  const handleCopyJson = async () => {
    if (!selectedMsg) return
    try {
      await navigator.clipboard.writeText(selectedMsg.lastJson)
      setCopied(true)
      setTimeout(() => setCopied(false), 2000)
    } catch {
      // ignore
    }
  }

  return (
    <div className="space-y-4 flex flex-col h-full min-h-0">
      {/* Top Controls: Filter & Counter */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 shrink-0">
        <div className="relative flex-1 max-w-md">
          <Search className="w-4 h-4 text-fg-muted absolute left-3 top-1/2 -translate-y-1/2" />
          <input
            type="text"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder={t('analyze.inspector.filterPlaceholder')}
            className="w-full min-h-[44px] pl-9 pr-3 py-2 bg-surface border border-border rounded-lg text-sm text-fg outline-none focus:border-info"
          />
        </div>

        <div className="flex items-center gap-2 text-xs text-fg-muted font-medium self-end sm:self-auto">
          <Activity className="w-4 h-4 text-info" />
          <span>{filteredStats.length} / {stats.length} mesaj tipi</span>
        </div>
      </div>

      {/* Messages Table */}
      <div className="flex-1 min-h-0 bg-surface border border-border rounded-xl overflow-hidden flex flex-col shadow-xs">
        <div className="overflow-x-auto overflow-y-auto flex-1 min-h-0">
          <table className="w-full text-left text-xs text-fg border-collapse">
            <thead className="bg-surface-2/70 text-fg-muted font-semibold sticky top-0 border-b border-border z-10">
              <tr>
                <th className="py-2.5 px-4 w-20">{t('analyze.inspector.colId')}</th>
                <th className="py-2.5 px-4">{t('analyze.inspector.colName')}</th>
                <th className="py-2.5 px-4 text-right w-28">{t('analyze.inspector.colRate')}</th>
                <th className="py-2.5 px-4 text-right w-28">{t('analyze.inspector.colCount')}</th>
                <th className="py-2.5 px-4 text-right w-28">{t('analyze.inspector.colAge')}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border/60 font-mono">
              {filteredStats.length === 0 ? (
                <tr>
                  <td colSpan={5} className="py-12 text-center text-fg-muted font-sans">
                    {t('analyze.inspector.empty')}
                  </td>
                </tr>
              ) : (
                filteredStats.map((item) => (
                  <tr
                    key={item.messageId}
                    onClick={() => setSelectedMsg(item)}
                    className="hover:bg-primary/5 active:bg-primary/10 transition-colors cursor-pointer select-none"
                  >
                    <td className="py-3 px-4 font-bold text-fg-muted">#{item.messageId}</td>
                    <td className="py-3 px-4 font-semibold text-fg font-sans">{item.name}</td>
                    <td className="py-3 px-4 text-right">
                      <span className="px-2 py-0.5 rounded bg-info/10 text-info font-bold">
                        {item.rateHz.toFixed(1)} Hz
                      </span>
                    </td>
                    <td className="py-3 px-4 text-right text-fg-muted">{item.count.toLocaleString()}</td>
                    <td className="py-3 px-4 text-right text-fg-muted">{formatAge(item.lastReceivedMsAgo)}</td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* JSON Message Detail Modal via Portal */}
      {selectedMsg &&
        createPortal(
          <div
            className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60"
            onClick={() => setSelectedMsg(null)}
          >
            <div
              className="bg-surface border border-border rounded-xl shadow-2xl max-w-2xl w-full max-h-[85vh] flex flex-col overflow-hidden animate-in fade-in zoom-in-95 duration-150"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="flex items-center justify-between px-5 py-4 border-b border-border bg-surface-2/40 shrink-0">
                <div className="flex items-center gap-2.5">
                  <span className="font-mono text-xs px-2 py-0.5 rounded bg-primary/10 text-primary font-bold">
                    #{selectedMsg.messageId}
                  </span>
                  <div>
                    <h3 className="text-base font-bold text-fg">{selectedMsg.name}</h3>
                    <span className="text-[11px] text-fg-muted font-normal block">
                      {t('analyze.inspector.modalTitle')}
                    </span>
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleCopyJson()}
                    className="min-h-touch px-3 py-1.5 rounded-lg border border-border bg-surface text-xs font-semibold text-fg hover:bg-surface-2 flex items-center gap-1.5 cursor-pointer transition-colors"
                  >
                    {copied ? <Check className="w-3.5 h-3.5 text-ok" /> : <Copy className="w-3.5 h-3.5" />}
                    <span>{copied ? t('analyze.inspector.copied') : t('analyze.inspector.copyJson')}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setSelectedMsg(null)}
                    className="min-h-touch min-w-[44px] p-2 rounded-lg text-fg-muted hover:text-fg hover:bg-surface-2 flex items-center justify-center cursor-pointer"
                  >
                    <X className="w-5 h-5" />
                  </button>
                </div>
              </div>

              <div className="p-4 overflow-y-auto flex-1 font-mono text-xs bg-bg/90">
                <pre className="text-fg whitespace-pre-wrap break-all leading-relaxed">
                  {selectedMsg.lastJson}
                </pre>
              </div>

              <div className="px-5 py-3 border-t border-border bg-surface-2/30 flex justify-end shrink-0">
                <button
                  type="button"
                  onClick={() => setSelectedMsg(null)}
                  className="min-h-touch px-5 py-2 rounded-lg bg-surface-2 border border-border text-xs font-bold text-fg hover:bg-border transition-colors cursor-pointer"
                >
                  {t('analyze.inspector.close')}
                </button>
              </div>
            </div>
          </div>,
          document.body,
        )}
    </div>
  )
}
