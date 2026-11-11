import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  Boxes,
  Loader2,
  Power,
  RotateCw,
  Search,
} from 'lucide-react'
import { getPluginsList, togglePluginEnabled, type PluginDetail } from '@/lib/plugins'
import { PluginStateBadge } from '@/components/plugins/PluginStateBadge'
import { PluginDetailPanel } from '@/components/plugins/PluginDetailPanel'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'
import { cn } from '@/lib/utils'

export function PluginsPage() {
  const { t } = useTranslation()
  const [plugins, setPlugins] = useState<PluginDetail[]>([])
  const [loading, setLoading] = useState(true)
  const [search, setSearch] = useState('')
  const [selectedPluginId, setSelectedPluginId] = useState<string | null>(null)

  // Disabling confirmation state
  const [pendingDisablePlugin, setPendingDisablePlugin] = useState<PluginDetail | null>(null)

  const reloadPlugins = async () => {
    setLoading(true)
    try {
      const list = await getPluginsList()
      setPlugins(list)
      if (list.length > 0 && !selectedPluginId) {
        setSelectedPluginId(list[0].id)
      }
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    let mounted = true
    getPluginsList()
      .then((list) => {
        if (mounted) {
          setPlugins(list)
          if (list.length > 0) {
            setSelectedPluginId((prev) => prev ?? list[0].id)
          }
        }
      })
      .catch(() => {})
      .finally(() => {
        if (mounted) {
          setLoading(false)
        }
      })
    return () => {
      mounted = false
    }
  }, [])

  const handleToggle = async (plugin: PluginDetail) => {
    if (plugin.enabled) {
      // Disabling: check if there are dependents
      if (plugin.dependents.length > 0) {
        setPendingDisablePlugin(plugin)
      } else {
        await togglePluginEnabled(plugin.id, false)
        await reloadPlugins()
      }
    } else {
      // Enabling
      await togglePluginEnabled(plugin.id, true)
      await reloadPlugins()
    }
  }

  const confirmDisable = async () => {
    if (!pendingDisablePlugin) return
    try {
      await togglePluginEnabled(pendingDisablePlugin.id, false)
      setPendingDisablePlugin(null)
      await reloadPlugins()
    } catch {
      // ignore
    }
  }

  const filteredPlugins = plugins.filter((p) => {
    const q = search.trim().toLowerCase()
    if (!q) return true
    return (
      p.name.toLowerCase().includes(q) ||
      p.id.toLowerCase().includes(q) ||
      p.capabilities.some((c) => c.toLowerCase().includes(q))
    )
  })

  const selectedPlugin = plugins.find((p) => p.id === selectedPluginId) ?? plugins[0] ?? null
  const activeCount = plugins.filter((p) => p.enabled).length

  return (
    <div className="h-full min-h-0 w-full flex flex-col overflow-hidden bg-bg p-4 sm:p-6">
      {/* Top Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-4 border-b border-border shrink-0">
        <div>
          <h1 className="text-xl sm:text-2xl font-bold tracking-tight text-fg">
            {t('plugins.title')}
          </h1>
          <p className="text-xs text-fg-muted mt-0.5">{t('plugins.desc')}</p>
        </div>

        <div className="flex items-center gap-3">
          <span className="text-xs font-semibold px-2.5 py-1 rounded-full bg-surface-2 text-fg-muted border border-border/60">
            {t('plugins.activeCount', { active: activeCount, total: plugins.length })}
          </span>
          <button
            type="button"
            onClick={() => void reloadPlugins()}
            disabled={loading}
            className="min-h-touch min-w-[44px] p-2 rounded-lg border border-border bg-surface hover:bg-surface-2 text-fg flex items-center justify-center cursor-pointer transition-colors shadow-xs"
            title="Yeniden Tara"
          >
            <RotateCw className={cn('w-4 h-4', loading && 'animate-spin')} />
          </button>
        </div>
      </div>

      {/* Main Two-Column Layout */}
      <div className="flex-1 min-h-0 pt-4 flex flex-col md:flex-row gap-5 overflow-hidden">
        {/* Left Column: Search & Plugins List */}
        <div className="w-full md:w-80 lg:w-96 flex flex-col gap-3 shrink-0 h-full min-h-0">
          <div className="relative shrink-0">
            <Search className="w-4 h-4 text-fg-muted absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t('plugins.searchPlaceholder')}
              className="w-full min-h-[44px] pl-9 pr-3 py-2 bg-surface border border-border rounded-lg text-sm text-fg outline-none focus:border-info"
            />
          </div>

          <div className="flex-1 min-h-0 overflow-y-auto space-y-2.5 pr-1">
            {loading && plugins.length === 0 ? (
              <div className="p-8 flex justify-center text-fg-muted">
                <Loader2 className="w-6 h-6 animate-spin" />
              </div>
            ) : filteredPlugins.length === 0 ? (
              <div className="p-8 text-center text-fg-muted border border-dashed border-border rounded-xl">
                {t('plugins.empty')}
              </div>
            ) : (
              filteredPlugins.map((p) => {
                const isSelected = p.id === selectedPluginId
                return (
                  <div
                    key={p.id}
                    onClick={() => setSelectedPluginId(p.id)}
                    className={cn(
                      'p-3.5 rounded-xl border transition-all cursor-pointer flex flex-col gap-2 select-none',
                      isSelected
                        ? 'bg-surface border-primary shadow-xs ring-1 ring-primary/40'
                        : 'bg-surface/60 border-border hover:bg-surface hover:border-border/80',
                    )}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <Boxes className="w-4 h-4 text-info shrink-0" />
                          <h3 className="text-sm font-bold text-fg truncate">{p.name}</h3>
                        </div>
                        <span className="font-mono text-[11px] text-fg-muted block truncate mt-0.5">
                          {p.id} · v{p.version}
                        </span>
                      </div>

                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation()
                          void handleToggle(p)
                        }}
                        className={cn(
                          'min-h-[44px] min-w-[44px] p-2 rounded-lg border flex items-center justify-center transition-all cursor-pointer shrink-0',
                          p.enabled
                            ? 'bg-ok/10 text-ok border-ok/30 hover:bg-ok/20'
                            : 'bg-surface-2 text-fg-muted border-border hover:bg-surface-2/80 hover:text-fg',
                        )}
                        title={p.enabled ? t('plugins.disable') : t('plugins.enable')}
                      >
                        <Power className="w-4 h-4" />
                      </button>
                    </div>

                    <div className="flex items-center justify-between gap-2 pt-1">
                      <PluginStateBadge state={p.state} />
                      {p.capabilities.length > 0 && (
                        <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-surface-2 text-fg-muted truncate max-w-[120px]">
                          {p.capabilities[0]}
                        </span>
                      )}
                    </div>
                  </div>
                )
              })
            )}
          </div>
        </div>

        {/* Right Column: Details Panel */}
        <div className="flex-1 min-h-0 h-full overflow-hidden">
          <PluginDetailPanel plugin={selectedPlugin} />
        </div>
      </div>

      {/* Disable confirmation dialog with dependents listing */}
      <ConfirmDialog
        open={pendingDisablePlugin !== null}
        onClose={() => setPendingDisablePlugin(null)}
        onConfirm={confirmDisable}
        requireSlide={false}
        title={t('plugins.disableConfirmTitle')}
        consequence={t('plugins.disableConfirmDesc', {
          dependents: pendingDisablePlugin?.dependents.join(', ') ?? '',
        })}
        confirmText={t('plugins.disable')}
      />
    </div>
  )
}
