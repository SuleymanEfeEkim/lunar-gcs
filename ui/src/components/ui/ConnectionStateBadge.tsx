import { useConnection } from '@/store/connection'
import { StatusBadge } from './StatusBadge'
import { connectionState } from '@/lib/connectionState'
import { useNow } from '@/hooks/useVehicleHealth'

export function ConnectionStateBadge() {
  const status = useConnection((s) => s.status)
  const signing = useConnection((s) => s.signing)
  const lostSilent = useConnection((s) => s.lostSilentForS)
  const lostAt = useConnection((s) => s.lostAt)
  const now = useNow(1000)
  // Live counter (same as the critical strip): silence before the event + time since.
  const lost =
    status === 'lost' && lostAt != null
      ? (lostSilent ?? 3) + Math.max(0, Math.floor((now - lostAt) / 1000))
      : lostSilent
  const st = connectionState(status, signing, lost)
  return (
    <StatusBadge tone={st.tone} dot title={st.hint} data-testid="connection-state-badge">
      {st.text}
    </StatusBadge>
  )
}
