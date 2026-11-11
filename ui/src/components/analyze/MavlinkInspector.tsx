import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { Activity, Check, Copy, Search, X } from 'lucide-react'
import { Button } from '@/components/ui/Button'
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
          <Search className="w-4 h-4 text-fg-muted absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
          <input
            type="text"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder={t('analyze.inspector.filterPlaceholder')}
            className="w-full min-h-[44px] pl-9 pr-3 py-2 bg-surface border border-border rounded-ctl text-sm text-fg outline-none focus:border-info text-control"
          />
        </div>

        <div className="flex items-center gap-2 text-xs text-fg-muted font-medium tabular-nums self-end sm:self-auto">
          <Activity className="w-4 h-4 text-info" />
          <span>{filteredStats.length} / {stats.length} mesaj tipi</span>
        </div>
      </div>

      {/* Messages Table */}
      <div className="flex-1 min-h-0 bg-surface border border-border rounded-ctl overflow-hidden flex flex-col">
        <div className="overflow-x-auto overflow-y-auto flex-1 min-h-0">
          <table className="w-full text-left text-xs text-fg border-collapse">
            <thead className="bg-surface-2 text-fg-muted label-caps sticky top-0 border-b border-border z-10 select-none">
              <tr>
                <th className="py-2 px-3 w-20">{t('analyze.inspector.colId')}</th>
                <th className="py-2 px-3">{t('analyze.inspector.colName')}</th>
                <th className="py-2 px-3 text-right w-28">{t('analyze.inspector.colRate')}</th>
                <th className="py-2 px-3 text-right w-28">{t('analyze.inspector.colCount')}</th>
                <th className="py-2 px-3 text-right w-28">{t('analyze.inspector.colAge')}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border/40 font-mono">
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
                    className="hover:bg-surface-2 transition-colors cursor-pointer select-none"
                  >
                    <td className="py-2 px-3 font-semibold text-fg-muted tabular-nums">#{item.messageId}</td>
                    <td className="py-2 px-3 font-semibold text-fg font-sans">{item.name}</td>
                    <td className="py-2 px-3 text-right">
                      <span className="px-1.5 py-0.5 rounded-badge bg-info-bg text-info font-bold tabular-nums">
                        {item.rateHz.toFixed(1)} Hz
                      </span>
                    </td>
                    <td className="py-2 px-3 text-right text-fg-muted tabular-nums">{item.count.toLocaleString()}</td>
                    <td className="py-2 px-3 text-right text-fg-muted tabular-nums">{formatAge(item.lastReceivedMsAgo)}</td>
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
            className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-scrim"
            onClick={() => setSelectedMsg(null)}
          >
            <div
              className="bg-surface border border-border rounded-ctl shadow-float max-w-2xl w-full max-h-[85vh] flex flex-col overflow-hidden animate-in fade-in zoom-in-95 duration-150"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="flex items-center justify-between px-4 py-3 border-b border-border bg-surface-2 shrink-0">
                <div className="flex items-center gap-2">
                  <span className="font-mono text-xs px-1.5 py-0.5 rounded-badge bg-info-bg text-info font-semibold tabular-nums">
                    #{selectedMsg.messageId}
                  </span>
                  <div>
                    <h3 className="text-sm font-semibold text-fg">{selectedMsg.name}</h3>
                    <span className="text-[11px] text-fg-muted font-normal block">
                      {t('analyze.inspector.modalTitle')}
                    </span>
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <Button
                    type="button"
                    kind="secondary"
                    onClick={() => void handleCopyJson()}
                    icon={copied ? <Check className="w-3.5 h-3.5 text-ok" /> : <Copy className="w-3.5 h-3.5" />}
                  >
                    {copied ? t('analyze.inspector.copied') : t('analyze.inspector.copyJson')}
                  </Button>
                  <button
                    type="button"
                    onClick={() => setSelectedMsg(null)}
                    className="p-1.5 text-fg-muted hover:text-fg rounded-ctl hover:bg-surface min-h-touch min-w-touch flex items-center justify-center cursor-pointer"
                    aria-label={t('common.close')}
                  >
                    <X className="w-4 h-4" />
                  </button>
                </div>
              </div>

              <div className="p-4 overflow-y-auto flex-1 font-mono text-xs bg-bg/90">
                <pre className="text-fg whitespace-pre-wrap break-all leading-relaxed">
                  {selectedMsg.lastJson}
                </pre>
              </div>

              <div className="px-4 py-3 border-t border-border bg-surface-2 flex justify-end shrink-0">
                <Button
                  type="button"
                  kind="secondary"
                  onClick={() => setSelectedMsg(null)}
                >
                  {t('analyze.inspector.close')}
                </Button>
              </div>
            </div>
          </div>,
          document.body,
        )}
    </div>
  )
}
