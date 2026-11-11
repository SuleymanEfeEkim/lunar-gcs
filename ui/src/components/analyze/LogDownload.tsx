import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Download, Folder, Loader2, XCircle, CheckCircle2, HardDrive } from 'lucide-react'
import {
  cancelLogDownload,
  getLogProgress,
  getLogsList,
  startLogDownload,
  type LogDownloadProgress,
  type LogEntry,
} from '@/lib/analyze'
import { useConnection } from '@/store/connection'

export function LogDownload() {
  const { t } = useTranslation()
  const isConnected = useConnection((s) => s.status === 'connected')

  const [logs, setLogs] = useState<LogEntry[]>([])
  const [loadingList, setLoadingList] = useState(false)
  const [destFolder, setDestFolder] = useState('~/.lunaruav/logs')
  const [progress, setProgress] = useState<LogDownloadProgress | null>(null)
  const [activeDownloadId, setActiveDownloadId] = useState<number | null>(null)
  const [errorMsg, setErrorMsg] = useState<string | null>(null)

  // Poll download progress when an active download is running
  useEffect(() => {
    if (activeDownloadId === null) return

    let mounted = true
    const timer = setInterval(async () => {
      try {
        const p = await getLogProgress()
        if (mounted) {
          setProgress(p)
          if (!p || p.status === 'complete') {
            if (p?.status === 'complete') {
              setTimeout(() => {
                if (mounted) {
                  setActiveDownloadId(null)
                  setProgress(null)
                }
              }, 2500)
            } else {
              setActiveDownloadId(null)
              setProgress(null)
            }
          }
        }
      } catch {
        // ignore
      }
    }, 250)

    return () => {
      mounted = false
      clearInterval(timer)
    }
  }, [activeDownloadId])

  const handleFetchList = async () => {
    if (!isConnected) return
    setLoadingList(true)
    setErrorMsg(null)
    try {
      const res = await getLogsList()
      setLogs(res)
    } catch (err: unknown) {
      const msg =
        typeof err === 'object' && err !== null && 'messageTr' in err
          ? String((err as { messageTr: string }).messageTr)
          : 'Log listesi alınamadı.'
      setErrorMsg(msg)
    } finally {
      setLoadingList(false)
    }
  }

  const handleStartDownload = async (log: LogEntry) => {
    setErrorMsg(null)
    setActiveDownloadId(log.id)

    // Formulate target file path
    const trimmedFolder = destFolder.trim() || '~/.lunaruav/logs'
    const cleanFolder = trimmedFolder.endsWith('/') || trimmedFolder.endsWith('\\')
      ? trimmedFolder.slice(0, -1)
      : trimmedFolder
    const targetFile = `${cleanFolder}/log_${log.id}.bin`

    try {
      await startLogDownload(log.id, log.size, targetFile)
    } catch (err: unknown) {
      const msg =
        typeof err === 'object' && err !== null && 'messageTr' in err
          ? String((err as { messageTr: string }).messageTr)
          : 'Log indirme başlatılamadı.'
      setErrorMsg(msg)
      setActiveDownloadId(null)
    }
  }

  const handleCancelDownload = async () => {
    try {
      await cancelLogDownload()
    } finally {
      setActiveDownloadId(null)
      setProgress(null)
    }
  }

  const formatSize = (bytes: number): string => {
    if (bytes === 0) return '0 B'
    if (bytes < 1024) return `${bytes} B`
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
  }

  const formatTime = (timeUtc: number): string => {
    if (!timeUtc || timeUtc === 0) return t('analyze.logs.unknownTime')
    try {
      const date = new Date(timeUtc * 1000)
      return date.toLocaleString()
    } catch {
      return t('analyze.logs.unknownTime')
    }
  }

  return (
    <div className="space-y-4 flex flex-col h-full min-h-0">
      {/* Top Configuration & Actions Card */}
      <div className="p-5 bg-surface border border-border rounded-xl shadow-xs space-y-4 shrink-0">
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div>
            <h3 className="text-base font-bold text-fg">{t('analyze.logs.title')}</h3>
            <p className="text-xs text-fg-muted mt-0.5">{t('analyze.logs.desc')}</p>
          </div>

          <button
            type="button"
            onClick={() => void handleFetchList()}
            disabled={loadingList || !isConnected}
            className="min-h-touch px-5 py-2 bg-primary text-primary-fg font-semibold rounded-lg hover:bg-primary-hover active:scale-[0.98] transition-all flex items-center gap-2 cursor-pointer shadow-xs disabled:opacity-50 disabled:cursor-not-allowed self-start sm:self-auto"
          >
            {loadingList ? <Loader2 className="w-4 h-4 animate-spin" /> : <HardDrive className="w-4 h-4" />}
            <span>{loadingList ? t('analyze.logs.loadingList') : t('analyze.logs.listBtn')}</span>
          </button>
        </div>

        {/* Destination folder input */}
        <div className="space-y-1.5 pt-1 border-t border-border/50">
          <label htmlFor="log-dest-folder" className="text-xs font-semibold text-fg flex items-center gap-1.5">
            <Folder className="w-3.5 h-3.5 text-info" />
            <span>{t('analyze.logs.downloadFolder')}</span>
          </label>
          <input
            id="log-dest-folder"
            type="text"
            value={destFolder}
            onChange={(e) => setDestFolder(e.target.value)}
            disabled={activeDownloadId !== null}
            className="w-full min-h-[44px] px-3 py-2 bg-bg border border-border rounded-lg text-sm font-mono text-fg outline-none focus:border-info disabled:opacity-60"
          />
        </div>
      </div>

      {/* Error alert */}
      {errorMsg && (
        <div className="p-3.5 text-xs font-semibold rounded-lg bg-danger/10 text-danger border border-danger/20 flex items-center gap-2">
          <XCircle className="w-4 h-4 shrink-0" />
          <span>{errorMsg}</span>
        </div>
      )}

      {/* Active Download Progress Card */}
      {progress && (
        <div className="p-4 bg-primary/5 border border-primary/30 rounded-xl space-y-3 shadow-xs animate-in fade-in duration-200">
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              {progress.status === 'complete' ? (
                <CheckCircle2 className="w-5 h-5 text-ok shrink-0" />
              ) : (
                <Loader2 className="w-5 h-5 text-primary animate-spin shrink-0" />
              )}
              <div>
                <h4 className="text-sm font-bold text-fg">
                  {progress.status === 'complete'
                    ? t('analyze.logs.complete')
                    : t('analyze.logs.downloading', { id: progress.id, pct: Math.round(progress.pct) })}
                </h4>
                <p className="text-xs text-fg-muted font-mono mt-0.5">
                  {t('analyze.logs.received', {
                    received: formatSize(progress.receivedBytes),
                    total: formatSize(progress.totalBytes),
                  })}
                </p>
              </div>
            </div>

            {progress.status !== 'complete' && (
              <button
                type="button"
                onClick={() => void handleCancelDownload()}
                className="min-h-touch px-3.5 py-1.5 rounded-lg border border-border bg-surface text-xs font-semibold text-danger hover:bg-danger/10 flex items-center gap-1.5 cursor-pointer transition-colors"
              >
                <XCircle className="w-4 h-4" />
                <span>{t('analyze.logs.cancelBtn')}</span>
              </button>
            )}
          </div>

          {/* Progress Bar */}
          <div className="w-full h-3 bg-surface-2 rounded-full overflow-hidden border border-border/50">
            <div
              className={`h-full transition-all duration-200 rounded-full ${
                progress.status === 'complete' ? 'bg-ok' : 'bg-primary'
              }`}
              style={{ width: `${Math.min(100, Math.max(0, progress.pct))}%` }}
            />
          </div>
        </div>
      )}

      {/* Logs Table */}
      <div className="flex-1 min-h-0 bg-surface border border-border rounded-xl overflow-hidden flex flex-col shadow-xs">
        <div className="overflow-x-auto overflow-y-auto flex-1 min-h-0">
          <table className="w-full text-left text-xs text-fg border-collapse">
            <thead className="bg-surface-2/70 text-fg-muted font-semibold sticky top-0 border-b border-border z-10">
              <tr>
                <th className="py-2.5 px-4 w-20">{t('analyze.logs.colId')}</th>
                <th className="py-2.5 px-4">{t('analyze.logs.colTime')}</th>
                <th className="py-2.5 px-4 text-right w-32">{t('analyze.logs.colSize')}</th>
                <th className="py-2.5 px-4 text-right w-32">{t('analyze.logs.colAction')}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border/60">
              {logs.length === 0 ? (
                <tr>
                  <td colSpan={4} className="py-12 text-center text-fg-muted">
                    {!isConnected ? t('analyze.logs.notConnected') : t('analyze.logs.noLogs')}
                  </td>
                </tr>
              ) : (
                logs.map((log) => {
                  const isCurrent = activeDownloadId === log.id

                  return (
                    <tr key={log.id} className="hover:bg-surface-2/40 transition-colors">
                      <td className="py-3 px-4 font-mono font-bold text-fg">#{log.id}</td>
                      <td className="py-3 px-4 text-fg-muted">{formatTime(log.timeUtc)}</td>
                      <td className="py-3 px-4 text-right font-mono font-semibold text-fg">
                        {formatSize(log.size)}
                      </td>
                      <td className="py-3 px-4 text-right">
                        <button
                          type="button"
                          onClick={() => void handleStartDownload(log)}
                          disabled={activeDownloadId !== null}
                          className="min-h-touch px-3 py-1.5 rounded-lg bg-primary text-primary-fg text-xs font-semibold hover:bg-primary-hover active:scale-[0.98] transition-all disabled:opacity-40 disabled:cursor-not-allowed inline-flex items-center gap-1.5 cursor-pointer shadow-xs"
                        >
                          {isCurrent ? (
                            <Loader2 className="w-3.5 h-3.5 animate-spin" />
                          ) : (
                            <Download className="w-3.5 h-3.5" />
                          )}
                          <span>{t('analyze.logs.downloadBtn')}</span>
                        </button>
                      </td>
                    </tr>
                  )
                })
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  )
}
