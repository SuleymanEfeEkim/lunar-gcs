import { useConnection } from '@/store/connection'
import { StatusBadge } from './StatusBadge'
import { connectionState } from '@/lib/connectionState'

export function ConnectionStateBadge() {
  const status = useConnection((s) => s.status)
  const signing = useConnection((s) => s.signing)
  const lost = useConnection((s) => s.lostSilentForS)
  const st = connectionState(status, signing, lost)
  return (
    <StatusBadge tone={st.tone} dot title={st.hint} data-testid="connection-state-badge">
      {st.text}
    </StatusBadge>
  )
}
