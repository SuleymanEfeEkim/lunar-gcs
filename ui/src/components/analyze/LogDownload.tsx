import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Download, Folder, Loader2, XCircle, CheckCircle2, HardDrive } from 'lucide-react'
import { Button } from '@/components/ui/Button'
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
      <div className="p-4 bg-surface border border-border rounded-ctl space-y-4 shrink-0">
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div>
            <h3 className="label-caps text-fg-muted">{t('analyze.logs.title')}</h3>
            <p className="text-xs text-fg-muted mt-0.5">{t('analyze.logs.desc')}</p>
          </div>

          <Button
            type="button"
            kind="primary"
            onClick={() => void handleFetchList()}
            disabled={loadingList || !isConnected}
            icon={loadingList ? <Loader2 className="w-4 h-4 animate-spin" /> : <HardDrive className="w-4 h-4" />}
          >
            {loadingList ? t('analyze.logs.loadingList') : t('analyze.logs.listBtn')}
          </Button>
        </div>

        {/* Destination folder input */}
        <div className="space-y-1.5 pt-1 border-t border-border">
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
            className="w-full min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control font-mono text-fg outline-none focus:border-info disabled:opacity-60"
          />
        </div>
      </div>

      {/* Error alert */}
      {errorMsg && (
        <div className="p-3 text-xs font-semibold rounded-ctl bg-danger-bg text-danger border border-danger/30 flex items-center gap-2">
          <XCircle className="w-4 h-4 shrink-0" />
          <span>{errorMsg}</span>
        </div>
      )}

      {/* Active Download Progress Card */}
      {progress && (
        <div className="p-4 bg-surface border border-border rounded-ctl space-y-3 animate-in fade-in duration-200">
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              {progress.status === 'complete' ? (
                <CheckCircle2 className="w-5 h-5 text-ok shrink-0" />
              ) : (
                <Loader2 className="w-5 h-5 text-info animate-spin shrink-0" />
              )}
              <div>
                <h4 className="text-sm font-semibold text-fg">
                  {progress.status === 'complete'
                    ? t('analyze.logs.complete')
                    : t('analyze.logs.downloading', { id: progress.id, pct: Math.round(progress.pct) })}
                </h4>
                <p className="text-xs text-fg-muted font-mono tabular-nums mt-0.5">
                  {t('analyze.logs.received', {
                    received: formatSize(progress.receivedBytes),
                    total: formatSize(progress.totalBytes),
                  })}
                </p>
              </div>
            </div>

            {progress.status !== 'complete' && (
              <Button
                type="button"
                kind="secondary"
                onClick={() => void handleCancelDownload()}
                icon={<XCircle className="w-4 h-4 text-danger" />}
              >
                {t('analyze.logs.cancelBtn')}
              </Button>
            )}
          </div>

          {/* Progress Bar */}
          <div className="w-full h-2 bg-surface-2 rounded-ctl overflow-hidden border border-border">
            <div
              className={`h-full transition-all duration-200 ${
                progress.status === 'complete' ? 'bg-ok' : 'bg-info'
              }`}
              style={{ width: `${Math.min(100, Math.max(0, progress.pct))}%` }}
            />
          </div>
        </div>
      )}

      {/* Logs Table */}
      <div className="flex-1 min-h-0 bg-surface border border-border rounded-ctl overflow-hidden flex flex-col">
        <div className="overflow-x-auto overflow-y-auto flex-1 min-h-0">
          <table className="w-full text-left text-xs text-fg border-collapse">
            <thead className="bg-surface-2 text-fg-muted label-caps sticky top-0 border-b border-border z-10 select-none">
              <tr>
                <th className="py-2 px-3 w-20">{t('analyze.logs.colId')}</th>
                <th className="py-2 px-3">{t('analyze.logs.colTime')}</th>
                <th className="py-2 px-3 text-right w-32">{t('analyze.logs.colSize')}</th>
                <th className="py-2 px-3 text-right w-32">{t('analyze.logs.colAction')}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border/40">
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
                    <tr key={log.id} className="hover:bg-surface-2 transition-colors">
                      <td className="py-2.5 px-3 font-mono font-semibold text-fg tabular-nums">#{log.id}</td>
                      <td className="py-2.5 px-3 text-fg-muted tabular-nums">{formatTime(log.timeUtc)}</td>
                      <td className="py-2.5 px-3 text-right font-mono font-semibold text-fg tabular-nums">
                        {formatSize(log.size)}
                      </td>
                      <td className="py-2.5 px-3 text-right">
                        <Button
                          type="button"
                          kind="secondary"
                          onClick={() => void handleStartDownload(log)}
                          disabled={activeDownloadId !== null}
                          icon={isCurrent ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Download className="w-3.5 h-3.5" />}
                        >
                          {t('analyze.logs.downloadBtn')}
                        </Button>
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
