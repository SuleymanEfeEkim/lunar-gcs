/**
 * Audible alerts (DESIGN.md §5): generated tones (no audio files) + Windows/OS speech.
 * Critical: two-tone beep every 10 s while active, spoken message on entry.
 * Caution: one short beep on entry.
 */

const VOLUME_KEY = 'lunaruav.alerts.volume'

export function loadAlertVolume(): number {
  try {
    const v = Number(localStorage.getItem(VOLUME_KEY))
    return Number.isFinite(v) && localStorage.getItem(VOLUME_KEY) !== null ? Math.min(1, Math.max(0, v)) : 1
  } catch {
    return 1
  }
}

export function saveAlertVolume(v: number): void {
  try {
    localStorage.setItem(VOLUME_KEY, String(Math.min(1, Math.max(0, v))))
  } catch {
    // ignore
  }
}

let ctx: AudioContext | null = null

function audio(): AudioContext | null {
  if (typeof window === 'undefined' || typeof window.AudioContext === 'undefined') return null
  if (!ctx) ctx = new window.AudioContext()
  if (ctx.state === 'suspended') void ctx.resume()
  return ctx
}

function tone(ac: AudioContext, freq: number, start: number, dur: number, vol: number): void {
  const osc = ac.createOscillator()
  const gain = ac.createGain()
  osc.type = 'square'
  osc.frequency.value = freq
  gain.gain.setValueAtTime(0, start)
  gain.gain.linearRampToValueAtTime(0.15 * vol, start + 0.01)
  gain.gain.setValueAtTime(0.15 * vol, start + dur - 0.02)
  gain.gain.linearRampToValueAtTime(0, start + dur)
  osc.connect(gain).connect(ac.destination)
  osc.start(start)
  osc.stop(start + dur)
}

/** Two-tone critical chime (high-low, twice). */
export function playCritical(): void {
  const vol = loadAlertVolume()
  const ac = audio()
  if (!ac || vol <= 0) return
  const t = ac.currentTime
  tone(ac, 1100, t, 0.16, vol)
  tone(ac, 750, t + 0.2, 0.16, vol)
  tone(ac, 1100, t + 0.45, 0.16, vol)
  tone(ac, 750, t + 0.65, 0.16, vol)
}

/** Single short caution beep. */
export function playCaution(): void {
  const vol = loadAlertVolume()
  const ac = audio()
  if (!ac || vol <= 0) return
  tone(ac, 880, ac.currentTime, 0.12, vol)
}

/** Speak a short Turkish message with the OS voice, if available. */
export function speak(text: string): void {
  const vol = loadAlertVolume()
  if (vol <= 0 || typeof window === 'undefined' || !('speechSynthesis' in window)) return
  const u = new SpeechSynthesisUtterance(text)
  u.lang = 'tr-TR'
  u.volume = vol
  u.rate = 1.05
  window.speechSynthesis.speak(u)
}
