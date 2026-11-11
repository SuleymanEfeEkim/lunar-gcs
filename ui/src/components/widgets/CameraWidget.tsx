import { useEffect, useRef, useState, useCallback } from 'react'
import { useTranslation } from 'react-i18next'
import {
  Play,
  Square,
  Maximize2,
  Minimize2,
  AlertTriangle,
  Video,
  Radio,
} from 'lucide-react'
import type { WidgetInstance } from '@/store/layout'
import { useLayout } from '@/store/layout'
import {
  isHttpMjpeg,
  isWebCodecsSupported,
  videoStart,
  videoStop,
  WebCodecsPlayer,
  type VideoStats,
} from '@/lib/video'
import { cn } from '@/lib/utils'

export interface CameraWidgetProps {
  widget: WidgetInstance
  isEditing?: boolean
  /** Called with the stream URL when the user starts a stream (used outside the widget layer). */
  onUrlChange?: (url: string) => void
}

const QUICK_PICKS = [
  { label: 'UDP RTP :5600', url: 'udp://0.0.0.0:5600' },
  { label: 'SIYI RTSP', url: 'rtsp://192.168.144.25:8554/main.264' },
  { label: 'HTTP MJPEG', url: 'http://192.168.144.25:8080/stream.mjpg' },
]

export function CameraWidget({ widget, isEditing, onUrlChange }: CameraWidgetProps) {
  const { t } = useTranslation()
  const updateWidget = useLayout((s) => s.updateWidget)

  const savedUrl = typeof widget.config?.url === 'string' ? widget.config.url : ''
  const [urlInput, setUrlInput] = useState(savedUrl)
  const [activeUrl, setActiveUrl] = useState('')
  const [isPlaying, setIsPlaying] = useState(false)
  const [isNoConnection, setIsNoConnection] = useState(false)
  const [stats, setStats] = useState<VideoStats>({
    fps: 0,
    latencyMs: 0,
    frameCount: 0,
    lastFrameTime: 0,
  })
  const [isFullscreen, setIsFullscreen] = useState(false)

  const containerRef = useRef<HTMLDivElement | null>(null)
  const canvasRef = useRef<HTMLCanvasElement | null>(null)
  const playerRef = useRef<WebCodecsPlayer | null>(null)
  const streamIdRef = useRef<string | null>(null)
  const lastFrameTimestampRef = useRef<number>(0)
  const lastReconnectAttemptRef = useRef<number>(0)

  // Synchronize fullscreen change
  useEffect(() => {
    const handleFullscreenChange = () => {
      setIsFullscreen(document.fullscreenElement === containerRef.current)
    }
    document.addEventListener('fullscreenchange', handleFullscreenChange)
    return () => {
      document.removeEventListener('fullscreenchange', handleFullscreenChange)
    }
  }, [])

  const toggleFullscreen = async () => {
    if (!containerRef.current) return
    try {
      if (document.fullscreenElement) {
        await document.exitFullscreen()
      } else {
        await containerRef.current.requestFullscreen()
      }
    } catch (err) {
      console.warn('Fullscreen toggle failed:', err)
    }
  }

  // Stop current stream cleanly
  const stopStream = useCallback(async () => {
    if (streamIdRef.current) {
      const sid = streamIdRef.current
      streamIdRef.current = null
      await videoStop(sid)
    }
    if (playerRef.current) {
      playerRef.current.destroy()
      playerRef.current = null
    }
    setIsPlaying(false)
    setActiveUrl('')
    setIsNoConnection(false)
    setStats({
      fps: 0,
      latencyMs: 0,
      frameCount: 0,
      lastFrameTime: 0,
    })
  }, [])

  // Start or restart stream
  const startStreamWithUrl = useCallback(
    async (streamUrl: string) => {
      const targetUrl = streamUrl.trim()
      if (!targetUrl) return

      await stopStream()

      setActiveUrl(targetUrl)
      setIsPlaying(true)
      setIsNoConnection(false)
      lastFrameTimestampRef.current = Date.now()
      lastReconnectAttemptRef.current = Date.now()

      // Save URL to widget config (and tell an embedding parent, e.g. the instrument panel)
      onUrlChange?.(targetUrl)
      updateWidget(widget.id, {
        config: {
          ...widget.config,
          url: targetUrl,
        },
      })

      if (isHttpMjpeg(targetUrl)) {
        // Plain <img> for HTTP MJPEG, no WebCodecs or Rust backend
        return
      }

      // Initialize WebCodecs player if supported
      if (canvasRef.current) {
        playerRef.current = new WebCodecsPlayer(canvasRef.current, (newStats) => {
          lastFrameTimestampRef.current = Date.now()
          setIsNoConnection(false)
          setStats(newStats)
        })
      }

      try {
        const sid = await videoStart(targetUrl, (frame) => {
          lastFrameTimestampRef.current = Date.now()
          setIsNoConnection(false)
          playerRef.current?.feedFrame(frame)
        })
        streamIdRef.current = sid
      } catch (err) {
        console.warn('Failed to start video stream:', err)
        setIsNoConnection(true)
      }
    },
    [stopStream, updateWidget, widget.id, widget.config, onUrlChange],
  )

  // Reconnection watchdog: 3 seconds without frames shows "no connection" and auto-reconnects every 3s
  useEffect(() => {
    if (!isPlaying || !activeUrl) return

    const interval = setInterval(() => {
      const now = Date.now()
      const timeSinceLastFrame = now - lastFrameTimestampRef.current

      if (timeSinceLastFrame >= 3000) {
        setIsNoConnection(true)

        // Auto-reconnect every 3 s
        if (now - lastReconnectAttemptRef.current >= 3000) {
          lastReconnectAttemptRef.current = now
          if (!isHttpMjpeg(activeUrl)) {
            // Re-trigger connection
            if (streamIdRef.current) {
              const oldSid = streamIdRef.current
              streamIdRef.current = null
              void videoStop(oldSid)
            }
            playerRef.current?.reset()

            void videoStart(activeUrl, (frame) => {
              lastFrameTimestampRef.current = Date.now()
              setIsNoConnection(false)
              playerRef.current?.feedFrame(frame)
            }).then((sid) => {
              streamIdRef.current = sid
            }).catch((e) => {
              console.warn('Auto-reconnect error:', e)
            })
          }
        }
      }
    }, 1000)

    return () => clearInterval(interval)
  }, [isPlaying, activeUrl])

  // Stop on unmount
  useEffect(() => {
    return () => {
      if (streamIdRef.current) {
        void videoStop(streamIdRef.current)
      }
      playerRef.current?.destroy()
    }
  }, [])

  const handleConnectClick = () => {
    if (urlInput.trim()) {
      void startStreamWithUrl(urlInput.trim())
    }
  }

  const handleQuickPick = (pickUrl: string) => {
    setUrlInput(pickUrl)
    void startStreamWithUrl(pickUrl)
  }

  const formatSourceLabel = (src: string) => {
    if (src.startsWith('udp://')) {
      const without = src.substring(6)
      return `UDP ${without}`
    }
    if (src.startsWith('rtsp://') || src.startsWith('rtsps://')) {
      try {
        const parsed = new URL(src)
        return `RTSP ${parsed.hostname}${parsed.port ? `:${parsed.port}` : ''}`
      } catch {
        return 'RTSP'
      }
    }
    if (isHttpMjpeg(src)) {
      try {
        const parsed = new URL(src)
        return `MJPEG ${parsed.hostname}`
      } catch {
        return 'MJPEG'
      }
    }
    return src
  }

  return (
    <div
      ref={containerRef}
      className={cn(
        'w-full h-full flex flex-col relative select-none overflow-hidden bg-black text-white',
        isFullscreen && 'fixed inset-0 z-50 rounded-none',
      )}
    >
      {!isPlaying ? (
        // Empty State: URL input, quick picks, and connect button
        <div className="flex-1 flex flex-col justify-center items-center p-4 bg-surface text-fg overflow-y-auto">
          <div className="w-full max-w-sm flex flex-col items-center gap-3">
            <div className="w-12 h-12 rounded-full bg-surface-2 flex items-center justify-center text-fg-muted mb-1">
              <Video className="w-6 h-6" aria-hidden="true" />
            </div>

            <div className="text-center">
              <div className="text-sm font-bold">{t('camera.title')}</div>
              <div className="text-xs text-fg-muted mt-0.5">
                {t('widgets.catalog.camera.desc')}
              </div>
            </div>

            {/* URL Input */}
            <div className="w-full flex items-center gap-2 mt-2">
              <input
                type="text"
                value={urlInput}
                onChange={(e) => setUrlInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') handleConnectClick()
                }}
                disabled={isEditing}
                placeholder={t('camera.urlPlaceholder')}
                className="flex-1 h-11 px-3 text-xs font-mono rounded border border-border bg-surface-2 text-fg focus:outline-none focus:ring-1 focus:ring-primary placeholder:text-fg-muted/60"
              />
              <button
                type="button"
                onClick={handleConnectClick}
                disabled={!urlInput.trim() || isEditing}
                className="h-11 px-4 text-xs font-bold rounded bg-primary text-primary-fg hover:opacity-90 disabled:opacity-40 transition-opacity flex items-center gap-1.5 cursor-pointer shrink-0"
              >
                <Play className="w-4 h-4 fill-current" aria-hidden="true" />
                <span>{t('camera.connect')}</span>
              </button>
            </div>

            {/* Quick Picks */}
            <div className="w-full flex flex-col gap-1.5 mt-1">
              <div className="text-[11px] font-semibold text-fg-muted">
                {t('camera.quickPicks')}:
              </div>
              <div className="flex flex-wrap gap-1.5">
                {QUICK_PICKS.map((pick) => (
                  <button
                    key={pick.url}
                    type="button"
                    onClick={() => handleQuickPick(pick.url)}
                    disabled={isEditing}
                    className="min-h-[32px] px-2.5 py-1 text-[11px] font-medium rounded border border-border/80 bg-surface-2 hover:bg-surface-3 active:scale-95 text-fg transition-all cursor-pointer"
                  >
                    {pick.label}
                  </button>
                ))}
              </div>
            </div>

            {!isWebCodecsSupported() && (
              <div className="w-full p-2.5 rounded bg-warning-bg/40 border border-warning/40 text-[11px] text-warning flex items-start gap-2 mt-2">
                <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
                <span>{t('camera.notSupported')}</span>
              </div>
            )}
          </div>
        </div>
      ) : (
        // Playing State: fills widget with object-fit contain, overlays stats and controls
        <div className="relative w-full h-full flex items-center justify-center bg-black overflow-hidden group">
          {isHttpMjpeg(activeUrl) ? (
            <img
              src={activeUrl}
              alt={t('camera.title')}
              onLoad={() => {
                lastFrameTimestampRef.current = Date.now()
                setIsNoConnection(false)
              }}
              onError={() => {
                setIsNoConnection(true)
              }}
              className="w-full h-full object-contain"
            />
          ) : (
            <canvas
              ref={canvasRef}
              className="w-full h-full object-contain"
            />
          )}

          {/* Small Top Overlay: Source, FPS, Latency, Stop & Fullscreen Controls */}
          <div className="absolute top-2 left-2 right-2 flex items-center justify-between pointer-events-none z-10">
            <div className="flex items-center gap-1.5 bg-black/75 text-white/90 px-2 py-1 rounded text-[11px] font-mono shadow-sm pointer-events-auto">
              <Radio className="w-3 h-3 text-info animate-pulse" aria-hidden="true" />
              <span className="font-semibold">{formatSourceLabel(activeUrl)}</span>
              <span className="text-white/40">|</span>
              <span>{t('camera.fps', { count: stats.fps })}</span>
              {stats.latencyMs > 0 && (
                <>
                  <span className="text-white/40">|</span>
                  <span>{t('camera.latency', { ms: stats.latencyMs })}</span>
                </>
              )}
            </div>

            <div className="flex items-center gap-1 bg-black/75 px-1.5 py-1 rounded shadow-sm pointer-events-auto">
              <button
                type="button"
                onClick={toggleFullscreen}
                aria-label={isFullscreen ? t('camera.exitFullscreen') : t('camera.fullscreen')}
                title={isFullscreen ? t('camera.exitFullscreen') : t('camera.fullscreen')}
                className="p-1 rounded text-white/80 hover:text-white hover:bg-white/20 transition-colors cursor-pointer"
              >
                {isFullscreen ? (
                  <Minimize2 className="w-3.5 h-3.5" aria-hidden="true" />
                ) : (
                  <Maximize2 className="w-3.5 h-3.5" aria-hidden="true" />
                )}
              </button>

              <button
                type="button"
                onClick={stopStream}
                aria-label={t('camera.disconnect')}
                title={t('camera.disconnect')}
                className="p-1 rounded text-danger hover:text-white hover:bg-danger transition-colors cursor-pointer"
              >
                <Square className="w-3.5 h-3.5 fill-current" aria-hidden="true" />
              </button>
            </div>
          </div>

          {/* "Bağlantı yok" / No connection overlay after 3 seconds without frames */}
          {isNoConnection && (
            <div className="absolute inset-0 flex flex-col items-center justify-center bg-black/70 pointer-events-none z-20">
              <div className="px-3 py-2 rounded bg-danger-bg border border-danger/60 text-danger text-xs font-bold flex items-center gap-2 shadow-lg animate-pulse">
                <AlertTriangle className="w-4 h-4 shrink-0" aria-hidden="true" />
                <span>{t('camera.noConnection')}</span>
              </div>
              <div className="text-[11px] text-white/70 mt-1 font-mono">
                {t('camera.reconnecting')}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  )
}
