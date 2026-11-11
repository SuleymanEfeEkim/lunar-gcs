import { Channel, invoke } from '@tauri-apps/api/core'
import { isTauri } from '@/lib/tauri'

/**
 * Parsed H.264 video frame packet received from the Rust video pipeline.
 */
export interface VideoFramePacket {
  isKeyframe: boolean
  timestampUs: number
  annexB: Uint8Array
}

export interface VideoStats {
  fps: number
  latencyMs: number
  frameCount: number
  lastFrameTime: number
}

/**
 * Parses raw IPC bytes into a structured VideoFramePacket.
 * Format:
 * - Byte 0: 1 for keyframe, 0 for delta frame
 * - Bytes 1..9: Big-endian u64 timestamp in microseconds
 * - Bytes 9..: Annex-B NAL unit bitstream
 */
export function parseVideoFrame(raw: number[] | Uint8Array): VideoFramePacket {
  const bytes = raw instanceof Uint8Array ? raw : new Uint8Array(raw)
  if (bytes.length < 9) {
    throw new Error(`Video frame packet too short: ${bytes.length} bytes (minimum is 9)`)
  }

  const isKeyframe = bytes[0] === 1
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const timestampUs = Number(view.getBigUint64(1, false))
  const annexB = bytes.subarray(9)

  return {
    isKeyframe,
    timestampUs,
    annexB,
  }
}

/**
 * Checks whether the browser / WebView2 supports the WebCodecs VideoDecoder API.
 */
export function isWebCodecsSupported(): boolean {
  return typeof window !== 'undefined' && 'VideoDecoder' in window
}

/**
 * Starts a video stream session via Tauri backend.
 */
export async function videoStart(
  url: string,
  onFrame: (frame: VideoFramePacket) => void,
): Promise<string> {
  if (!isTauri()) {
    throw new Error('RTSP/UDP video sadece masaüstü uygulamasında çalışır')
  }

  const channel = new Channel<number[] | Uint8Array>()
  channel.onmessage = (data) => {
    try {
      const frame = parseVideoFrame(data)
      onFrame(frame)
    } catch (err) {
      console.warn('Failed to parse incoming video frame:', err)
    }
  }

  return invoke<string>('video_start', { url, onFrame: channel })
}

/**
 * Stops an active video stream session.
 */
export async function videoStop(id: string): Promise<void> {
  if (!isTauri()) return
  await invoke('video_stop', { id })
}

/**
 * Checks if a given stream URL is an HTTP/HTTPS MJPEG stream.
 */
export function isHttpMjpeg(url: string): boolean {
  const trimmed = url.trim().toLowerCase()
  return trimmed.startsWith('http://') || trimmed.startsWith('https://')
}

/**
 * WebCodecs VideoDecoder player for Annex-B H.264 video rendering onto a canvas.
 */
export class WebCodecsPlayer {
  private canvas: HTMLCanvasElement
  private ctx: CanvasRenderingContext2D | null = null
  private decoder: VideoDecoder | null = null
  private hasKeyframe = false
  private onStats?: (stats: VideoStats) => void
  private frameCount = 0
  private fpsCounter = 0
  private lastFpsCalcTime = performance.now()
  private currentFps = 0
  private isDestroyed = false

  constructor(
    canvas: HTMLCanvasElement,
    onStats?: (stats: VideoStats) => void,
  ) {
    this.canvas = canvas
    this.ctx = canvas.getContext('2d')
    this.onStats = onStats
    this.initDecoder()
  }

  private initDecoder() {
    if (!isWebCodecsSupported()) return

    try {
      this.decoder = new VideoDecoder({
        output: (frame: VideoFrame) => {
          this.handleFrame(frame)
        },
        error: (err: unknown) => {
          console.warn('VideoDecoder error encountered:', err)
          this.hasKeyframe = false
          this.recreateDecoder()
        },
      })

      // Configure for H.264 Baseline / Main / High profiles with low latency
      this.decoder.configure({
        codec: 'avc1.42E01E',
        optimizeForLatency: true,
        hardwareAcceleration: 'prefer-hardware',
      })
    } catch (e) {
      console.warn('Could not initialize VideoDecoder:', e)
      this.decoder = null
    }
  }

  private recreateDecoder() {
    if (this.isDestroyed) return
    try {
      if (this.decoder && this.decoder.state !== 'closed') {
        this.decoder.close()
      }
    } catch {
      // ignore close errors
    }
    this.initDecoder()
  }

  private handleFrame(frame: VideoFrame) {
    if (this.isDestroyed) {
      frame.close()
      return
    }

    if (this.canvas.width !== frame.displayWidth || this.canvas.height !== frame.displayHeight) {
      this.canvas.width = frame.displayWidth
      this.canvas.height = frame.displayHeight
    }

    if (this.ctx) {
      this.ctx.drawImage(frame, 0, 0, this.canvas.width, this.canvas.height)
    }

    const frameTimestamp = frame.timestamp
    frame.close()

    this.frameCount++
    this.fpsCounter++

    const now = performance.now()
    if (now - this.lastFpsCalcTime >= 1000) {
      this.currentFps = Math.round((this.fpsCounter * 1000) / (now - this.lastFpsCalcTime))
      this.fpsCounter = 0
      this.lastFpsCalcTime = now
    }

    if (this.onStats) {
      const nowMs = Date.now()
      const latencyMs = frameTimestamp > 0
        ? Math.max(0, Math.round((nowMs * 1000 - frameTimestamp) / 1000))
        : 0

      this.onStats({
        fps: this.currentFps,
        latencyMs,
        frameCount: this.frameCount,
        lastFrameTime: now,
      })
    }
  }

  /**
   * Feeds an incoming Annex-B frame packet to the decoder.
   */
  public feedFrame(packet: VideoFramePacket) {
    if (this.isDestroyed || !this.decoder || this.decoder.state !== 'configured') {
      return
    }

    // Always wait for the first keyframe before feeding delta frames
    if (!this.hasKeyframe) {
      if (!packet.isKeyframe) {
        return
      }
      this.hasKeyframe = true
    }

    try {
      const chunk = new EncodedVideoChunk({
        type: packet.isKeyframe ? 'key' : 'delta',
        timestamp: packet.timestampUs,
        data: packet.annexB,
      })

      this.decoder.decode(chunk)
    } catch (err) {
      console.warn('Failed to decode video chunk:', err)
      this.hasKeyframe = false
    }
  }

  /**
   * Resets the player state, clearing decoder queues and keyframe tracking.
   */
  public reset() {
    this.hasKeyframe = false
    this.fpsCounter = 0
    this.currentFps = 0
    this.recreateDecoder()
  }

  /**
   * Closes the decoder and releases resources.
   */
  public destroy() {
    this.isDestroyed = true
    if (this.decoder) {
      try {
        if (this.decoder.state !== 'closed') {
          this.decoder.close()
        }
      } catch {
        // ignore
      }
      this.decoder = null
    }
  }
}
