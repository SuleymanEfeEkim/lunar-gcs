import { Channel, invoke } from '@tauri-apps/api/core'
import { isTauri } from '@/lib/tauri'

export type FirmwareReleaseType = 'official' | 'beta' | 'dev'

export interface ManifestFirmware {
  version: string
  releaseType: FirmwareReleaseType
  url: string
  gitSha: string | null
  boardId: number
  platform: string | null
}

export interface DetectedBoardInfo {
  boardId: number
  name: string
  port: string | null
  isBootloader: boolean
}

export type FirmwareProgress =
  | { stage: 'detecting' }
  | { stage: 'erasing' }
  | { stage: 'programming'; pct: number }
  | { stage: 'verifying' }
  | { stage: 'rebooting' }
  | { stage: 'done' }
  | { stage: 'failed'; reason: string }

export interface FirmwareFlashRequest {
  sourceType: 'url' | 'file'
  source: string
  targetBoardId?: number
}

// Outside the desktop app (plain browser preview) there is no serial port and no Rust core:
// show nothing instead of made-up boards, versions or a fake "done" (no fake data rule).
export async function firmwareList(boardId?: number): Promise<ManifestFirmware[]> {
  if (!isTauri()) return []
  const res = await invoke<ManifestFirmware[]>('firmware_list', { boardId })
  return Array.isArray(res) ? res : []
}

export async function firmwareDetectBoard(): Promise<DetectedBoardInfo | null> {
  if (!isTauri()) return null
  return invoke<DetectedBoardInfo | null>('firmware_detect_board')
}

export async function firmwareFlash(
  req: FirmwareFlashRequest,
  onProgress: (p: FirmwareProgress) => void
): Promise<void> {
  if (!isTauri()) {
    throw new Error('Firmware yükleme sadece masaüstü uygulamasında çalışır')
  }
  const channel = new Channel<FirmwareProgress>()
  channel.onmessage = (msg) => {
    onProgress(msg)
  }

  return invoke<void>('firmware_flash', {
    req,
    onProgress: channel,
  })
}
