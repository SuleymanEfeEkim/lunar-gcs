import type { Tone } from '@/components/ui/StatusBadge'

export interface ConnectionState {
  tone: Tone
  text: string
  /** Longer explanation for the tooltip. */
  hint: string
}

/**
 * DESIGN.md §6 — the single connection/signing state. An unsigned link is never green.
 * Pure function so the three states are unit-tested.
 */
export function connectionState(
  status: 'idle' | 'connecting' | 'waiting' | 'connected' | 'lost',
  signing: boolean,
  lostSilentForS: number | null,
): ConnectionState {
  switch (status) {
    case 'connected':
      return signing
        ? { tone: 'ok', text: 'Bağlı · imzalı', hint: 'MAVLink2 imzalı bağlantı' }
        : {
            tone: 'warn',
            text: 'Bağlı · korumasız',
            hint: 'İmzasız bağlantı: başka bir GCS araca komut gönderebilir. Ayarlar › İmza anahtarları.',
          }
    case 'lost':
      return {
        tone: 'critical',
        text: lostSilentForS != null ? `Bağlantı koptu (${lostSilentForS} s)` : 'Bağlantı koptu',
        hint: 'Araçtan heartbeat gelmiyor',
      }
    case 'connecting':
      return { tone: 'danger', text: 'Bağlanıyor…', hint: 'Bağlantı açılıyor' }
    case 'waiting':
      return { tone: 'danger', text: 'Araç bekleniyor…', hint: 'Bağlantı açık, araçtan heartbeat yok' }
    case 'idle':
    default:
      return { tone: 'danger', text: 'Bağlı değil', hint: 'Araç bağlı değil' }
  }
}

