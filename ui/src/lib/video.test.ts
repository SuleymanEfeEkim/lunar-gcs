import { describe, expect, it } from 'vitest'
import {
  isHttpMjpeg,
  isWebCodecsSupported,
  parseVideoFrame,
  videoStart,
  videoStop,
  WebCodecsPlayer,
} from './video'

describe('video library', () => {
  describe('parseVideoFrame', () => {
    it('correctly unpacks keyframe, timestamp, and Annex-B payload', () => {
      // Byte 0: 1 (keyframe)
      // Bytes 1..8: 1000000 us (0x00000000000F4240)
      // Bytes 9..: Annex-B NAL [0, 0, 0, 1, 0x67, 0x42]
      const raw = new Uint8Array([
        1,
        0, 0, 0, 0, 0, 15, 66, 64, // 1_000_000 in big-endian u64
        0, 0, 0, 1, 0x67, 0x42,
      ])

      const frame = parseVideoFrame(raw)
      expect(frame.isKeyframe).toBe(true)
      expect(frame.timestampUs).toBe(1000000)
      expect(Array.from(frame.annexB)).toEqual([0, 0, 0, 1, 0x67, 0x42])
    })

    it('correctly unpacks delta frame', () => {
      const raw = new Uint8Array([
        0, // delta frame
        0, 0, 0, 0, 0, 0, 0, 42,
        0, 0, 0, 1, 0x41,
      ])

      const frame = parseVideoFrame(raw)
      expect(frame.isKeyframe).toBe(false)
      expect(frame.timestampUs).toBe(42)
      expect(Array.from(frame.annexB)).toEqual([0, 0, 0, 1, 0x41])
    })

    it('accepts number array input', () => {
      const raw = [1, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 1]
      const frame = parseVideoFrame(raw)
      expect(frame.isKeyframe).toBe(true)
      expect(frame.timestampUs).toBe(5)
      expect(Array.from(frame.annexB)).toEqual([0, 0, 0, 1])
    })

    it('throws when payload is less than 9 bytes', () => {
      expect(() => parseVideoFrame([1, 2, 3, 4, 5, 6, 7, 8])).toThrow(/too short/)
    })
  })

  describe('isHttpMjpeg', () => {
    it('detects http and https URLs', () => {
      expect(isHttpMjpeg('http://192.168.1.10:8080/stream.mjpg')).toBe(true)
      expect(isHttpMjpeg('https://example.com/cam.mjpg')).toBe(true)
      expect(isHttpMjpeg('  http://localhost:8000/ ')).toBe(true)
    })

    it('rejects udp and rtsp URLs', () => {
      expect(isHttpMjpeg('udp://0.0.0.0:5600')).toBe(false)
      expect(isHttpMjpeg('rtsp://192.168.144.25:8554/main.264')).toBe(false)
      expect(isHttpMjpeg('0.0.0.0:5600')).toBe(false)
    })
  })

  describe('videoStart & videoStop', () => {
    it('starts and stops gracefully in mock environment', async () => {
      let receivedFrame = false
      const streamId = await videoStart('udp://0.0.0.0:5600', () => {
        receivedFrame = true
      })
      expect(streamId).toContain('mock-stream-')
      expect(receivedFrame).toBe(false)

      await expect(videoStop(streamId)).resolves.toBeUndefined()
    })
  })

  describe('WebCodecsPlayer', () => {
    it('initializes and handles feedFrame / reset / destroy safely', () => {
      const canvas = document.createElement('canvas')
      const player = new WebCodecsPlayer(canvas)

      // Feed a delta frame before keyframe (should be dropped)
      player.feedFrame({
        isKeyframe: false,
        timestampUs: 100,
        annexB: new Uint8Array([0, 0, 0, 1, 0x41]),
      })

      // Feed keyframe
      player.feedFrame({
        isKeyframe: true,
        timestampUs: 200,
        annexB: new Uint8Array([0, 0, 0, 1, 0x67, 0x42]),
      })

      player.reset()
      player.destroy()
    })

    it('reports isWebCodecsSupported properly', () => {
      const supported = isWebCodecsSupported()
      expect(typeof supported).toBe('boolean')
    })
  })
})
