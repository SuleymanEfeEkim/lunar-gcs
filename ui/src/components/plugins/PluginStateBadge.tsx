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
        <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-semibold bg-ok/10 text-ok border border-ok/20">
          <CheckCircle2 className="w-3.5 h-3.5" />
          <span>{t('plugins.state.ready')}</span>
        </span>
      )
    case 'running':
      return (
        <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-semibold bg-ok/15 text-ok border border-ok/30">
          <PlayCircle className="w-3.5 h-3.5 animate-pulse" />
          <span>{t('plugins.state.running')}</span>
        </span>
      )
    case 'disabled':
      return (
        <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-semibold bg-surface-2 text-fg-muted border border-border">
          <PauseCircle className="w-3.5 h-3.5" />
          <span>{t('plugins.state.disabled')}</span>
        </span>
      )
    case 'waiting':
      return (
        <span
          className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-semibold bg-warning/10 text-warning border border-warning/20"
          title={state.detail?.join(', ')}
        >
          <AlertTriangle className="w-3.5 h-3.5" />
          <span>{t('plugins.state.waiting')}</span>
        </span>
      )
    case 'missingDeps':
      return (
        <span
          className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-semibold bg-warning/10 text-warning border border-warning/20"
          title={state.detail?.join(', ')}
        >
          <AlertTriangle className="w-3.5 h-3.5" />
          <span>{t('plugins.state.missingDeps')}</span>
        </span>
      )
    case 'error':
      return (
        <span
          className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-semibold bg-danger/10 text-danger border border-danger/20"
          title={state.detail}
        >
          <AlertCircle className="w-3.5 h-3.5" />
          <span>{t('plugins.state.error')}</span>
        </span>
      )
    case 'crashed':
      return (
        <span
          className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-semibold bg-danger/15 text-danger border border-danger/30"
          title={state.detail}
        >
          <XCircle className="w-3.5 h-3.5" />
          <span>{t('plugins.state.crashed')}</span>
        </span>
      )
  }
}
