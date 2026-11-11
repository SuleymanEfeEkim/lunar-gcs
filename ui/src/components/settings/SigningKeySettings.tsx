import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { KeyRound, Plus, ShieldCheck, Trash2, Loader2, Info } from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { createSigningKey, deleteSigningKey, listSigningKeys, type KeyInfo } from '@/lib/telemetry'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'

export function SigningKeySettings() {
  const { t } = useTranslation()
  const [keys, setKeys] = useState<KeyInfo[]>([])
  const [loading, setLoading] = useState(true)
  const [isCreating, setIsCreating] = useState(false)

  // Create form state
  const [name, setName] = useState('')
  const [method, setMethod] = useState<'random' | 'passphrase'>('random')
  const [passphrase, setPassphrase] = useState('')
  const [createLoading, setCreateLoading] = useState(false)
  const [formError, setFormError] = useState<string | null>(null)

  // Delete state
  const [keyToDelete, setKeyToDelete] = useState<KeyInfo | null>(null)

  const reloadKeys = async () => {
    setLoading(true)
    try {
      const res = await listSigningKeys()
      setKeys(res)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    let mounted = true
    listSigningKeys()
      .then((res) => {
        if (mounted) {
          setKeys(res)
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

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault()
    const trimmedName = name.trim()
    if (!trimmedName) {
      setFormError('Anahtar adı boş olamaz.')
      return
    }

    if (method === 'passphrase' && !passphrase.trim()) {
      setFormError('Parola boş olamaz.')
      return
    }

    setCreateLoading(true)
    setFormError(null)

    try {
      await createSigningKey(trimmedName, method === 'passphrase' ? passphrase.trim() : null)
      setIsCreating(false)
      setName('')
      setPassphrase('')
      await reloadKeys()
    } catch (err: unknown) {
      const msg = typeof err === 'object' && err !== null && 'messageTr' in err
        ? String((err as { messageTr: string }).messageTr)
        : 'Anahtar oluşturulamadı.'
      setFormError(msg)
    } finally {
      setCreateLoading(false)
    }
  }

  const handleDelete = async () => {
    if (!keyToDelete) return
    try {
      await deleteSigningKey(keyToDelete.name)
      setKeyToDelete(null)
      await reloadKeys()
    } catch {
      // ignore
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
        <div>
          <h2 className="text-title text-fg">{t('settings.keys.title')}</h2>
          <p className="text-xs text-fg-muted mt-1">{t('settings.keys.desc')}</p>
        </div>
        {!isCreating && (
          <Button
            type="button"
            kind="primary"
            onClick={() => {
              setIsCreating(true)
              setName('')
              setPassphrase('')
              setFormError(null)
            }}
            icon={<Plus className="w-4 h-4" />}
          >
            {t('settings.keys.create')}
          </Button>
        )}
      </div>

      {/* Security note */}
      <div className="p-3 rounded-ctl bg-surface border border-border flex items-center gap-2.5 text-xs text-fg-muted">
        <Info className="w-4 h-4 text-info shrink-0" />
        <span>{t('settings.keys.neverDisplayed')}</span>
      </div>

      {/* Create Key Form */}
      {isCreating && (
        <form
          onSubmit={handleCreate}
          className="p-4 bg-surface border border-border rounded-ctl space-y-4"
        >
          <h3 className="text-sm font-semibold text-fg">{t('settings.keys.create')}</h3>

          {formError && (
            <div className="p-3 text-xs font-semibold rounded-ctl bg-danger-bg text-danger border border-danger/30">
              {formError}
            </div>
          )}

          <div className="space-y-1.5">
            <label htmlFor="key-name" className="text-xs font-semibold text-fg">
              {t('settings.keys.name')}
            </label>
            <input
              id="key-name"
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t('settings.keys.namePlaceholder')}
              className="w-full min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control text-fg outline-none focus:border-info"
            />
          </div>

          <div className="space-y-1.5">
            <label className="text-xs font-semibold text-fg block">
              {t('settings.keys.genMethod')}
            </label>
            <div className="flex flex-wrap items-center gap-4 pt-1">
              <label className="flex items-center gap-2 text-sm text-fg cursor-pointer select-none">
                <input
                  type="radio"
                  name="gen-method"
                  checked={method === 'random'}
                  onChange={() => setMethod('random')}
                  className="w-4 h-4 text-info focus:ring-0 cursor-pointer"
                />
                <span>{t('settings.keys.random')}</span>
              </label>

              <label className="flex items-center gap-2 text-sm text-fg cursor-pointer select-none">
                <input
                  type="radio"
                  name="gen-method"
                  checked={method === 'passphrase'}
                  onChange={() => setMethod('passphrase')}
                  className="w-4 h-4 text-info focus:ring-0 cursor-pointer"
                />
                <span>{t('settings.keys.passphrase')}</span>
              </label>
            </div>
          </div>

          {method === 'passphrase' && (
            <div className="space-y-1.5">
              <label htmlFor="key-passphrase" className="text-xs font-semibold text-fg">
                {t('settings.keys.passphraseLabel')}
              </label>
              <input
                id="key-passphrase"
                type="password"
                value={passphrase}
                onChange={(e) => setPassphrase(e.target.value)}
                placeholder={t('settings.keys.passphrasePlaceholder')}
                className="w-full min-h-[44px] px-3 py-1.5 bg-surface border border-border rounded-ctl text-control text-fg outline-none focus:border-info"
              />
            </div>
          )}

          <div className="flex items-center justify-end gap-2.5 pt-1">
            <Button
              type="button"
              kind="secondary"
              onClick={() => setIsCreating(false)}
              disabled={createLoading}
            >
              {t('settings.profiles.cancel')}
            </Button>
            <Button
              type="submit"
              kind="primary"
              disabled={createLoading}
              icon={createLoading ? <Loader2 className="w-4 h-4 animate-spin" /> : undefined}
            >
              {t('settings.keys.create')}
            </Button>
          </div>
        </form>
      )}

      {/* Keys List */}
      <div className="space-y-3">
        {loading ? (
          <div className="p-8 flex justify-center text-fg-muted">
            <Loader2 className="w-5 h-5 animate-spin text-info" />
          </div>
        ) : keys.length === 0 ? (
          <div className="p-8 text-center text-fg-muted border border-dashed border-border rounded-ctl">
            {t('settings.keys.empty')}
          </div>
        ) : (
          keys.map((k) => (
            <div
              key={k.name}
              className="p-4 bg-surface border border-border rounded-ctl flex flex-col sm:flex-row sm:items-center justify-between gap-4"
            >
              <div className="flex items-start gap-3">
                <div className="w-8 h-8 rounded-ctl bg-ok-bg text-ok flex items-center justify-center shrink-0 mt-0.5">
                  <KeyRound className="w-4 h-4" />
                </div>
                <div>
                  <div className="flex items-center gap-2">
                    <h4 className="text-sm font-semibold text-fg">{k.name}</h4>
                    <span className="text-[10px] px-1.5 py-0.5 rounded-badge bg-ok-bg text-ok font-semibold border border-ok/30 flex items-center gap-1">
                      <ShieldCheck className="w-3 h-3" />
                      SHA-256
                    </span>
                  </div>
                  <div className="mt-1">
                    <span className="text-xs text-fg-muted font-mono bg-surface-2 px-1.5 py-0.5 rounded-badge border border-border">
                      {t('settings.keys.fingerprint')}: {k.fingerprint}
                    </span>
                  </div>
                </div>
              </div>

              <Button
                type="button"
                kind="secondary"
                onClick={() => setKeyToDelete(k)}
                icon={<Trash2 className="w-3.5 h-3.5 text-danger" />}
              >
                {t('settings.keys.delete')}
              </Button>
            </div>
          ))
        )}
      </div>

      {/* Delete Confirmation Dialog */}
      <ConfirmDialog
        open={keyToDelete !== null}
        onClose={() => setKeyToDelete(null)}
        onConfirm={handleDelete}
        requireSlide={false}
        title={t('settings.keys.deleteConfirmTitle')}
        consequence={t('settings.keys.deleteConfirmDesc', { name: keyToDelete?.name ?? '' })}
        confirmText={t('settings.keys.delete')}
      />
    </div>
  )
}
