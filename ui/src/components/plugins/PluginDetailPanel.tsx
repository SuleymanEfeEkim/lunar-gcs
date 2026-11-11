import { useTranslation } from 'react-i18next'
import {
  Boxes,
  Code,
  Folder,
  Info,
  Layers,
  Link,
  Shield,
  Users,
} from 'lucide-react'
import type { PluginDetail } from '@/lib/plugins'
import { PluginStateBadge } from './PluginStateBadge'

interface PluginDetailPanelProps {
  plugin: PluginDetail | null
}

export function PluginDetailPanel({ plugin }: PluginDetailPanelProps) {
  const { t } = useTranslation()

  if (!plugin) {
    return (
      <div className="h-full flex flex-col items-center justify-center p-8 text-center text-fg-muted border border-border rounded-ctl bg-surface">
        <Boxes className="w-10 h-10 text-fg-muted/40 mb-3" />
        <p className="text-sm font-medium">{t('plugins.empty')}</p>
      </div>
    )
  }

  return (
    <div className="h-full flex flex-col overflow-y-auto bg-surface border border-border rounded-ctl p-5 space-y-5">
      {/* Header Info */}
      <div className="flex flex-col sm:flex-row sm:items-start justify-between gap-4 pb-4 border-b border-border">
        <div>
          <div className="flex items-center gap-2.5">
            <h2 className="text-base font-semibold text-fg">{plugin.name}</h2>
            <span className="font-mono text-xs px-1.5 py-0.5 rounded-badge bg-surface-2 text-fg-muted border border-border">
              v{plugin.version}
            </span>
          </div>
          <span className="font-mono text-xs text-fg-muted block mt-0.5">id: {plugin.id}</span>
          <p className="text-xs text-fg-muted mt-2 leading-relaxed">
            {plugin.description || 'Açıklama belirtilmemiş.'}
          </p>
        </div>

        <div className="shrink-0 self-start sm:self-auto">
          <PluginStateBadge state={plugin.state} />
        </div>
      </div>

      {/* State Detail Alert if any */}
      {(plugin.state.type === 'missingDeps' ||
        plugin.state.type === 'waiting' ||
        plugin.state.type === 'error' ||
        plugin.state.type === 'crashed') && (
        <div className="p-3.5 rounded-ctl bg-warn-bg border border-warn/30 text-warn text-xs space-y-1">
          <span className="font-semibold block">Durum Detayı:</span>
          {Array.isArray(plugin.state.detail) ? (
            <ul className="list-disc list-inside space-y-0.5 font-mono text-[11px]">
              {plugin.state.detail.map((d, i) => (
                <li key={i}>{d}</li>
              ))}
            </ul>
          ) : (
            <p className="font-mono text-[11px]">{plugin.state.detail}</p>
          )}
        </div>
      )}

      {/* Stage 8b stub notice */}
      <div className="p-3 rounded-ctl bg-surface-2 border border-border flex items-start gap-2.5 text-xs text-fg-muted">
        <Info className="w-4 h-4 text-info shrink-0 mt-0.5" />
        <span>{t('plugins.stubNotice')}</span>
      </div>

      {/* Capabilities */}
      <div className="space-y-2">
        <h3 className="label-caps text-fg-muted flex items-center gap-1.5">
          <Layers className="w-3.5 h-3.5 text-info" />
          <span>{t('plugins.capabilities')}</span>
        </h3>
        {plugin.capabilities.length === 0 ? (
          <p className="text-xs text-fg-muted italic">{t('plugins.noCapabilities')}</p>
        ) : (
          <div className="flex flex-wrap gap-1.5">
            {plugin.capabilities.map((cap) => (
              <span
                key={cap}
                className="px-2 py-0.5 rounded-badge bg-info-bg text-info border border-info/30 text-xs font-mono font-medium"
              >
                {cap}
              </span>
            ))}
          </div>
        )}
      </div>

      {/* Permissions */}
      <div className="space-y-2">
        <h3 className="label-caps text-fg-muted flex items-center gap-1.5">
          <Shield className="w-3.5 h-3.5 text-warn" />
          <span>{t('plugins.permissions')}</span>
        </h3>
        {plugin.permissions.length === 0 ? (
          <p className="text-xs text-fg-muted italic">{t('plugins.noPermissions')}</p>
        ) : (
          <div className="flex flex-wrap gap-1.5">
            {plugin.permissions.map((perm) => (
              <span
                key={perm}
                className="px-2 py-0.5 rounded-badge bg-warn-bg text-warn border border-warn/30 text-xs font-mono font-medium"
              >
                {perm}
              </span>
            ))}
          </div>
        )}
      </div>

      {/* Dependencies & Dependents */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
        {/* Dependencies */}
        <div className="space-y-2 p-3 bg-surface-2 border border-border rounded-ctl">
          <h4 className="label-caps text-fg-muted flex items-center gap-1.5">
            <Link className="w-3.5 h-3.5 text-fg-muted" />
            <span>{t('plugins.dependencies')}</span>
          </h4>
          {plugin.dependencies.length === 0 ? (
            <p className="text-xs text-fg-muted italic">{t('plugins.noDeps')}</p>
          ) : (
            <ul className="space-y-1 font-mono text-xs">
              {plugin.dependencies.map((dep) => (
                <li key={dep} className="px-2 py-1 rounded-ctl bg-surface border border-border text-fg">
                  {dep}
                </li>
              ))}
            </ul>
          )}
        </div>

        {/* Dependents */}
        <div className="space-y-2 p-3 bg-surface-2 border border-border rounded-ctl">
          <h4 className="label-caps text-fg-muted flex items-center gap-1.5">
            <Code className="w-3.5 h-3.5 text-fg-muted" />
            <span>{t('plugins.dependents')}</span>
          </h4>
          {plugin.dependents.length === 0 ? (
            <p className="text-xs text-fg-muted italic">{t('plugins.noDependents')}</p>
          ) : (
            <ul className="space-y-1 font-mono text-xs">
              {plugin.dependents.map((dep) => (
                <li key={dep} className="px-2 py-1 rounded-ctl bg-surface border border-border text-fg font-semibold">
                  {dep}
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      {/* Authors & Path Info */}
      <div className="pt-2 border-t border-border space-y-2 text-xs text-fg-muted font-mono">
        {plugin.authors.length > 0 && (
          <div className="flex items-center gap-2">
            <Users className="w-3.5 h-3.5 text-fg-muted shrink-0" />
            <span>{t('plugins.authors')}: {plugin.authors.join(', ')}</span>
          </div>
        )}
        <div className="flex items-start gap-2">
          <Folder className="w-3.5 h-3.5 text-fg-muted shrink-0 mt-0.5" />
          <span className="break-all">{t('plugins.path')}: {plugin.path}</span>
        </div>
      </div>
    </div>
  )
}
