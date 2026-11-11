import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Edit2, Plus, Trash2, Radio } from 'lucide-react'
import { Button } from '@/components/ui/Button'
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
          <h2 className="text-title text-fg">{t('settings.profiles.title')}</h2>
          <p className="text-xs text-fg-muted mt-1">{t('settings.profiles.desc')}</p>
        </div>
        {!isCreating && !editingProfile && (
          <Button
            type="button"
            kind="primary"
            onClick={startCreate}
            icon={<Plus className="w-4 h-4" />}
          >
            {t('settings.profiles.add')}
          </Button>
        )}
      </div>

      {/* Add / Edit Form */}
      {(isCreating || editingProfile) && (
        <form
          onSubmit={handleSubmit}
          className="p-4 bg-surface border border-border rounded-ctl space-y-4"
        >
          <h3 className="text-sm font-semibold text-fg">
            {editingProfile ? t('settings.profiles.edit') : t('settings.profiles.add')}
          </h3>

          {formError && (
            <div className="p-3 text-xs font-semibold rounded-ctl bg-danger-bg text-danger border border-danger/30">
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
                className="w-full min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control text-fg outline-none focus:border-info"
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
                className="w-full min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control font-mono text-fg outline-none focus:border-info"
              />
              <p className="text-[11px] text-fg-muted mt-0.5">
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
              className="w-full min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control text-fg outline-none focus:border-info cursor-pointer"
            >
              <option value="">{t('settings.profiles.noKey')}</option>
              {keys.map((k) => (
                <option key={k.name} value={k.name}>
                  {k.name} ({k.fingerprint})
                </option>
              ))}
            </select>
          </div>

          <div className="flex items-center justify-end gap-2.5 pt-1">
            <Button
              type="button"
              kind="secondary"
              onClick={cancelForm}
            >
              {t('settings.profiles.cancel')}
            </Button>
            <Button
              type="submit"
              kind="primary"
            >
              {t('settings.profiles.save')}
            </Button>
          </div>
        </form>
      )}

      {/* Profiles list */}
      <div className="space-y-3">
        {profiles.length === 0 ? (
          <div className="p-8 text-center text-fg-muted border border-dashed border-border rounded-ctl">
            {t('settings.profiles.empty')}
          </div>
        ) : (
          profiles.map((p) => (
            <div
              key={p.id}
              className="p-4 bg-surface border border-border rounded-ctl flex flex-col sm:flex-row sm:items-center justify-between gap-4"
            >
              <div className="flex items-start gap-3">
                <div className="w-8 h-8 rounded-ctl bg-info-bg text-info flex items-center justify-center shrink-0 mt-0.5">
                  <Radio className="w-4 h-4" />
                </div>
                <div>
                  <h4 className="text-sm font-semibold text-fg">{p.name}</h4>
                  <div className="flex flex-wrap items-center gap-2 mt-1">
                    <span className="font-mono text-xs px-1.5 py-0.5 rounded-badge bg-surface-2 text-fg-muted border border-border">
                      {p.address}
                    </span>
                    {p.keyName && (
                      <span className="text-xs px-1.5 py-0.5 rounded-badge bg-ok-bg text-ok font-medium border border-ok/30">
                        🔑 {p.keyName}
                      </span>
                    )}
                  </div>
                </div>
              </div>

              <div className="flex items-center gap-2 self-end sm:self-auto">
                <Button
                  type="button"
                  kind="secondary"
                  onClick={() => startEdit(p)}
                  icon={<Edit2 className="w-3.5 h-3.5" />}
                >
                  {t('settings.profiles.edit')}
                </Button>
                <Button
                  type="button"
                  kind="secondary"
                  onClick={() => setProfileToDelete(p)}
                  icon={<Trash2 className="w-3.5 h-3.5 text-danger" />}
                >
                  {t('settings.profiles.delete')}
                </Button>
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
