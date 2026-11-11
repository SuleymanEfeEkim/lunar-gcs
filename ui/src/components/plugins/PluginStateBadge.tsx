import { useTranslation } from 'react-i18next'
import { AlertCircle, AlertTriangle, CheckCircle2, PauseCircle, PlayCircle, XCircle } from 'lucide-react'
import type { PluginState } from '@/lib/plugins'

interface PluginStateBadgeProps {
  state: PluginState
}

export function PluginStateBadge({ state }: PluginStateBadgeProps) {
  const { t } = useTranslation()

  switch (state.type) {
    case 'ready':
      return (
        <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-badge text-xs font-semibold bg-ok-bg text-ok border border-ok/30">
          <CheckCircle2 className="w-3 h-3" />
          <span>{t('plugins.state.ready')}</span>
        </span>
      )
    case 'running':
      return (
        <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-badge text-xs font-semibold bg-ok-bg text-ok border border-ok/30">
          <PlayCircle className="w-3 h-3 animate-pulse" />
          <span>{t('plugins.state.running')}</span>
        </span>
      )
    case 'disabled':
      return (
        <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-badge text-xs font-semibold bg-surface-2 text-fg-muted border border-border">
          <PauseCircle className="w-3 h-3" />
          <span>{t('plugins.state.disabled')}</span>
        </span>
      )
    case 'waiting':
      return (
        <span
          className="inline-flex items-center gap-1 px-2 py-0.5 rounded-badge text-xs font-semibold bg-warn-bg text-warn border border-warn/30"
          title={state.detail?.join(', ')}
        >
          <AlertTriangle className="w-3 h-3" />
          <span>{t('plugins.state.waiting')}</span>
        </span>
      )
    case 'missingDeps':
      return (
        <span
          className="inline-flex items-center gap-1 px-2 py-0.5 rounded-badge text-xs font-semibold bg-warn-bg text-warn border border-warn/30"
          title={state.detail?.join(', ')}
        >
          <AlertTriangle className="w-3 h-3" />
          <span>{t('plugins.state.missingDeps')}</span>
        </span>
      )
    case 'error':
      return (
        <span
          className="inline-flex items-center gap-1 px-2 py-0.5 rounded-badge text-xs font-semibold bg-danger-bg text-danger border border-danger/30"
          title={state.detail}
        >
          <AlertCircle className="w-3 h-3" />
          <span>{t('plugins.state.error')}</span>
        </span>
      )
    case 'crashed':
      return (
        <span
          className="inline-flex items-center gap-1 px-2 py-0.5 rounded-badge text-xs font-semibold bg-danger-bg text-danger border border-danger/30"
          title={state.detail}
        >
          <XCircle className="w-3 h-3" />
          <span>{t('plugins.state.crashed')}</span>
        </span>
      )
  }
}
