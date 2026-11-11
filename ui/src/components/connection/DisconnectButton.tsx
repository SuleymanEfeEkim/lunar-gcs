import { useState } from 'react'
import { Unplug } from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'
import { useConnection } from '@/store/connection'

/**
 * DESIGN.md §8 — "Bağlantıyı kes" is quiet (ghost) but always asks first: dropping the link while
 * the vehicle flies can trigger the GCS failsafe.
 */
export function DisconnectButton({ compact = false }: { compact?: boolean }) {
  const disconnect = useConnection((s) => s.disconnect)
  const armed = useConnection((s) => s.telemetry?.armed ?? false)
  const [open, setOpen] = useState(false)

  return (
    <>
      <Button
        kind="ghost"
        data-testid="connection-bar-disconnect-button"
        icon={<Unplug className="w-4 h-4" aria-hidden="true" />}
        iconOnly={compact}
        aria-label="Bağlantıyı kes"
        title="Bağlantıyı kes"
        onClick={() => setOpen(true)}
      >
        Bağlantıyı kes
      </Button>
      <ConfirmDialog
        open={open}
        onClose={() => setOpen(false)}
        onConfirm={async () => {
          setOpen(false)
          await disconnect()
        }}
        title="Bağlantı kesilsin mi?"
        consequence={
          armed
            ? 'Araç ARMED. Bağlantı kesilirse telemetri ve komut gönderme durur; araçta GCS failsafe (FS_GCS_ENABLE) tetiklenebilir.'
            : 'Telemetri akışı durur ve araca komut gönderilemez.'
        }
        requireSlide={false}
      />
    </>
  )
}
