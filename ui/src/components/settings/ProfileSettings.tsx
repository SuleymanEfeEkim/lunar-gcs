import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Edit2, Plus, Trash2, Radio } from 'lucide-react'
import { useSettingsStore, type ConnectionProfile } from '@/store/settings'
import { listSigningKeys, type KeyInfo } from '@/lib/telemetry'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'

export function ProfileSettings() {
  const { t } = useTranslation()
  const profiles = useSettingsStore((s) => s.profiles)
  const saveProfile = useSettingsStore((s) => s.saveProfile)
  const deleteProfile = useSettingsStore((s) => s.deleteProfile)

  const [keys, setKeys] = useState<KeyInfo[]>([])
  const [editingProfile, setEditingProfile] = useState<ConnectionProfile | null>(null)
  const [isCreating, setIsCreating] = useState(false)

  // Form states
  const [name, setName] = useState('')
  const [address, setAddress] = useState('')
  const [keyName, setKeyName] = useState<string>('')
  const [formError, setFormError] = useState<string | null>(null)

  // Confirm delete
  const [profileToDelete, setProfileToDelete] = useState<ConnectionProfile | null>(null)

  useEffect(() => {
    let mounted = true
    listSigningKeys()
      .then((k) => {
        if (mounted) setKeys(k)
      })
      .catch(() => {})
    return () => {
      mounted = false
    }
  }, [])

  const startCreate = () => {
    setEditingProfile(null)
    setName('')
    setAddress('udp:0.0.0.0:14550')
    setKeyName('')
    setFormError(null)
    setIsCreating(true)
  }

  const startEdit = (p: ConnectionProfile) => {
    setIsCreating(false)
    setEditingProfile(p)
    setName(p.name)
    setAddress(p.address)
    setKeyName(p.keyName ?? '')
    setFormError(null)
  }

  const cancelForm = () => {
    setIsCreating(false)
    setEditingProfile(null)
    setFormError(null)
  }

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const trimmedName = name.trim()
    const trimmedAddr = address.trim()

    if (!trimmedName) {
      setFormError('Profil adı boş olamaz.')
      return
    }
    if (!trimmedAddr) {
      setFormError('Bağlantı adresi boş olamaz.')
      return
    }

    saveProfile({
      id: editingProfile ? editingProfile.id : undefined,
      name: trimmedName,
      address: trimmedAddr,
      keyName: keyName.trim() ? keyName.trim() : null,
    })

    cancelForm()
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold text-fg">{t('settings.profiles.title')}</h2>
          <p className="text-xs text-fg-muted mt-1">{t('settings.profiles.desc')}</p>
        </div>
        {!isCreating && !editingProfile && (
          <button
            type="button"
            onClick={startCreate}
            className="min-h-touch px-4 py-2 bg-primary text-primary-fg font-semibold rounded-lg hover:bg-primary-hover active:scale-[0.98] transition-all flex items-center gap-2 cursor-pointer shadow-xs self-start sm:self-auto"
          >
            <Plus className="w-4 h-4" />
            <span>{t('settings.profiles.add')}</span>
          </button>
        )}
      </div>

      {/* Add / Edit Form */}
      {(isCreating || editingProfile) && (
        <form
          onSubmit={handleSubmit}
          className="p-5 bg-surface border border-info/40 rounded-xl space-y-4 shadow-sm"
        >
          <h3 className="text-sm font-bold text-fg">
            {editingProfile ? t('settings.profiles.edit') : t('settings.profiles.add')}
          </h3>

          {formError && (
            <div className="p-3 text-xs font-semibold rounded-lg bg-danger/10 text-danger border border-danger/20">
              {formError}
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <div className="space-y-1.5">
              <label htmlFor="profile-name" className="text-xs font-semibold text-fg">
                {t('settings.profiles.name')}
              </label>
              <input
                id="profile-name"
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={t('settings.profiles.namePlaceholder')}
                className="w-full min-h-touch px-3 py-2 bg-bg border border-border rounded-lg text-sm text-fg outline-none focus:border-info"
              />
            </div>

            <div className="space-y-1.5">
              <label htmlFor="profile-address" className="text-xs font-semibold text-fg">
                {t('settings.profiles.address')}
              </label>
              <input
                id="profile-address"
                type="text"
                value={address}
                onChange={(e) => setAddress(e.target.value)}
                placeholder="udp:0.0.0.0:14550 veya serial:/dev/ttyUSB0:57600"
                className="w-full min-h-touch px-3 py-2 bg-bg border border-border rounded-lg text-sm font-mono text-fg outline-none focus:border-info"
              />
              <p className="text-[11px] text-fg-muted">
                {t(
                  'settings.profiles.advancedHelp',
                  'Gelişmiş bağlantı dizesi (örn. udp:0.0.0.0:14550, tcp:127.0.0.1:5762, serial:/dev/ttyUSB0:57600)',
                )}
              </p>
            </div>
          </div>

          <div className="space-y-1.5">
            <label htmlFor="profile-key" className="text-xs font-semibold text-fg">
              {t('settings.profiles.key')}
            </label>
            <select
              id="profile-key"
              value={keyName}
              onChange={(e) => setKeyName(e.target.value)}
              className="w-full min-h-touch px-3 py-2 bg-bg border border-border rounded-lg text-sm text-fg outline-none focus:border-info cursor-pointer"
            >
              <option value="">{t('settings.profiles.noKey')}</option>
              {keys.map((k) => (
                <option key={k.name} value={k.name}>
                  {k.name} ({k.fingerprint})
                </option>
              ))}
            </select>
          </div>

          <div className="flex items-center justify-end gap-3 pt-2">
            <button
              type="button"
              onClick={cancelForm}
              className="min-h-touch px-4 py-2 border border-border rounded-lg text-sm font-medium text-fg hover:bg-surface-2 transition-colors cursor-pointer"
            >
              {t('settings.profiles.cancel')}
            </button>
            <button
              type="submit"
              className="min-h-touch px-5 py-2 bg-primary text-primary-fg rounded-lg text-sm font-semibold hover:bg-primary-hover active:scale-[0.98] transition-all cursor-pointer shadow-xs"
            >
              {t('settings.profiles.save')}
            </button>
          </div>
        </form>
      )}

      {/* Profiles list */}
      <div className="space-y-3">
        {profiles.length === 0 ? (
          <div className="p-8 text-center text-fg-muted border border-dashed border-border rounded-xl">
            {t('settings.profiles.empty')}
          </div>
        ) : (
          profiles.map((p) => (
            <div
              key={p.id}
              className="p-4 bg-surface border border-border rounded-xl flex flex-col sm:flex-row sm:items-center justify-between gap-4 shadow-xs"
            >
              <div className="flex items-start gap-3">
                <div className="w-9 h-9 rounded-lg bg-info/10 text-info flex items-center justify-center shrink-0 mt-0.5">
                  <Radio className="w-5 h-5" />
                </div>
                <div>
                  <h4 className="text-sm font-bold text-fg">{p.name}</h4>
                  <div className="flex flex-wrap items-center gap-2 mt-1">
                    <span className="font-mono text-xs px-2 py-0.5 rounded bg-surface-2 text-fg-muted border border-border/50">
                      {p.address}
                    </span>
                    {p.keyName && (
                      <span className="text-xs px-2 py-0.5 rounded bg-ok/10 text-ok font-medium border border-ok/20">
                        🔑 {p.keyName}
                      </span>
                    )}
                  </div>
                </div>
              </div>

              <div className="flex items-center gap-2 self-end sm:self-auto">
                <button
                  type="button"
                  onClick={() => startEdit(p)}
                  className="min-h-touch px-3 py-1.5 rounded-lg border border-border text-xs font-semibold text-fg hover:bg-surface-2 flex items-center gap-1.5 cursor-pointer transition-colors"
                >
                  <Edit2 className="w-3.5 h-3.5" />
                  <span>{t('settings.profiles.edit')}</span>
                </button>
                <button
                  type="button"
                  onClick={() => setProfileToDelete(p)}
                  className="min-h-touch px-3 py-1.5 rounded-lg border border-border text-xs font-semibold text-danger hover:bg-danger/10 flex items-center gap-1.5 cursor-pointer transition-colors"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                  <span>{t('settings.profiles.delete')}</span>
                </button>
              </div>
            </div>
          ))
        )}
      </div>

      {/* Delete Confirmation Dialog */}
      <ConfirmDialog
        open={profileToDelete !== null}
        onClose={() => setProfileToDelete(null)}
        onConfirm={() => {
          if (profileToDelete) {
            deleteProfile(profileToDelete.id)
            setProfileToDelete(null)
          }
        }}
        requireSlide={false}
        title={t('settings.profiles.deleteConfirmTitle')}
        consequence={t('settings.profiles.deleteConfirmDesc', { name: profileToDelete?.name ?? '' })}
        confirmText={t('settings.profiles.delete')}
      />
    </div>
  )
}
