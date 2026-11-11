import { create } from 'zustand'
import {
  diffParamsCache,
  diffParamsFile,
  downloadParamBlob,
  exportParamFile,
  getAllParams,
  getFailsafeIssues,
  getParamStatus,
  isUiError,
  pullParams,
  setParam,
  type FailsafeIssue,
  type ParamDiff,
  type ParamPullStatus,
  type UiError,
  type UiParam,
} from '@/lib/params'
import type { UiEvent } from '@/lib/telemetry'

export type ParamFilter = 'all' | 'changed' | 'standard' | 'advanced' | 'protected'

export interface WriteResult {
  status: 'ok' | 'mismatch' | 'timeout' | 'error'
  message?: string
}

export interface DiffDialogState {
  open: boolean
  title: string
  diffs: ParamDiff[]
}

export interface ParamsState {
  params: UiParam[]
  pullStatus: ParamPullStatus
  failsafeIssues: FailsafeIssue[]
  failsafeOpen: boolean
  draftValues: Record<string, number>
  externalChanges: Record<string, number>
  rebootRequiredParams: string[]
  writeResults: Record<string, WriteResult>
  searchQuery: string
  activeFilter: ParamFilter
  selectedParamName: string | null
  isPulling: boolean
  isWriting: boolean
  diffDialog: DiffDialogState
  error: UiError | null

  // Actions
  pull: () => Promise<void>
  refresh: () => Promise<void>
  setDraftValue: (name: string, value: number) => void
  revertDraft: (name: string) => void
  revertAllDrafts: () => void
  writeParam: (name: string, confirmCritical?: boolean) => Promise<boolean>
  writeAllDirty: (confirmCritical?: boolean) => Promise<void>
  setSearchQuery: (q: string) => void
  setActiveFilter: (f: ParamFilter) => void
  selectParam: (name: string | null) => void
  toggleFailsafeOpen: () => void
  openDiff: (diffs: ParamDiff[], title: string) => void
  closeDiff: () => void
  applyDiffSelection: (
    items: { name: string; value: number }[],
    confirmCritical: boolean,
  ) => Promise<void>
  exportFile: () => Promise<void>
  importFile: (fileContent: string) => Promise<void>
  compareCache: () => Promise<void>
  onExternalChange: (name: string, newVal: number) => void
  handleParamEvent: (e: UiEvent) => void
  reset: () => void
}

const initialDiffState: DiffDialogState = {
  open: false,
  title: '',
  diffs: [],
}

export const useParamsStore = create<ParamsState>((set, get) => ({
  params: [],
  pullStatus: { status: 'idle' },
  failsafeIssues: [],
  failsafeOpen: true,
  draftValues: {},
  externalChanges: {},
  rebootRequiredParams: [],
  writeResults: {},
  searchQuery: '',
  activeFilter: 'all',
  selectedParamName: null,
  isPulling: false,
  isWriting: false,
  diffDialog: initialDiffState,
  error: null,

  pull: async () => {
    set({ isPulling: true, error: null })
    try {
      await pullParams()

      // Poll pull status until complete or incomplete
      const pollTimer = setInterval(async () => {
        try {
          const status = await getParamStatus()
          set({ pullStatus: status })

          if (status.status === 'complete' || status.status === 'incomplete') {
            clearInterval(pollTimer)
            const [params, failsafe] = await Promise.all([getAllParams(), getFailsafeIssues()])
            set({
              params,
              failsafeIssues: failsafe,
              isPulling: false,
            })
          }
        } catch {
          clearInterval(pollTimer)
          set({ isPulling: false })
        }
      }, 150)
    } catch (e) {
      set({
        isPulling: false,
        error: isUiError(e)
          ? e
          : { code: 'pullError', messageTr: 'Parametre indirme başarısız', detail: String(e) },
      })
    }
  },

  refresh: async () => {
    try {
      const [params, failsafe, status] = await Promise.all([
        getAllParams(),
        getFailsafeIssues(),
        getParamStatus(),
      ])
      set({ params, failsafeIssues: failsafe, pullStatus: status })
    } catch (e) {
      if (isUiError(e)) set({ error: e })
    }
  },

  setDraftValue: (name: string, value: number) => {
    const param = get().params.find((p) => p.name === name)
    const originalValue = param?.value
    const draftValues = { ...get().draftValues }

    if (originalValue !== undefined && Math.abs(originalValue - value) < 1e-6) {
      delete draftValues[name]
    } else {
      draftValues[name] = value
    }

    set({ draftValues })
  },

  revertDraft: (name: string) => {
    const draftValues = { ...get().draftValues }
    delete draftValues[name]
    set({ draftValues })
  },

  revertAllDrafts: () => {
    set({ draftValues: {} })
  },

  writeParam: async (name: string, confirmCritical = false): Promise<boolean> => {
    const val = get().draftValues[name]
    if (val === undefined) return false

    try {
      const updated = await setParam(name, val, confirmCritical)

      // Update param list with updated value
      const params = get().params.map((p) => (p.name === name ? updated : p))
      const draftValues = { ...get().draftValues }
      delete draftValues[name]

      const rebootRequiredParams = [...get().rebootRequiredParams]
      if (updated.metadata?.rebootRequired && !rebootRequiredParams.includes(name)) {
        rebootRequiredParams.push(name)
      }

      const writeResults = {
        ...get().writeResults,
        [name]: { status: 'ok' as const },
      }

      set({ params, draftValues, rebootRequiredParams, writeResults })

      // Refresh failsafe issues
      const issues = await getFailsafeIssues()
      set({ failsafeIssues: issues })
      return true
    } catch (e) {
      let status: 'mismatch' | 'timeout' | 'error' = 'error'
      let message = 'Yazma hatası'

      if (isUiError(e)) {
        message = e.messageTr
        if (e.code === 'mismatch') status = 'mismatch'
        else if (e.code === 'timeout') status = 'timeout'
      }

      set({
        writeResults: {
          ...get().writeResults,
          [name]: { status, message },
        },
      })
      return false
    }
  },

  writeAllDirty: async (confirmCritical = false) => {
    const dirtyEntries = Object.entries(get().draftValues)
    if (dirtyEntries.length === 0) return

    set({ isWriting: true })
    for (const [name] of dirtyEntries) {
      await get().writeParam(name, confirmCritical)
    }
    set({ isWriting: false })
  },

  setSearchQuery: (searchQuery: string) => set({ searchQuery }),

  setActiveFilter: (activeFilter: ParamFilter) => set({ activeFilter }),

  selectParam: (selectedParamName: string | null) => set({ selectedParamName }),

  toggleFailsafeOpen: () => set((s) => ({ failsafeOpen: !s.failsafeOpen })),

  openDiff: (diffs: ParamDiff[], title: string) => {
    set({ diffDialog: { open: true, title, diffs } })
  },

  closeDiff: () => {
    set({ diffDialog: initialDiffState })
  },

  applyDiffSelection: async (
    items: { name: string; value: number }[],
    confirmCritical: boolean,
  ) => {
    set({ isWriting: true })
    for (const item of items) {
      get().setDraftValue(item.name, item.value)
      await get().writeParam(item.name, confirmCritical)
    }
    set({ isWriting: false, diffDialog: initialDiffState })
  },

  exportFile: async () => {
    try {
      const content = await exportParamFile()
      if (content) {
        downloadParamBlob(content, 'parameters.param')
      }
    } catch (e) {
      if (isUiError(e)) set({ error: e })
    }
  },

  importFile: async (fileContent: string) => {
    try {
      const diffs = await diffParamsFile(fileContent)
      set({
        diffDialog: {
          open: true,
          title: 'Dosyadan Parametre Yükle (.param)',
          diffs,
        },
      })
    } catch (e) {
      set({
        error: isUiError(e)
          ? e
          : { code: 'diffError', messageTr: 'Parametre dosyası karşılaştırılamadı', detail: String(e) },
      })
    }
  },

  compareCache: async () => {
    try {
      const diffs = await diffParamsCache()
      set({
        diffDialog: {
          open: true,
          title: 'Önbellekten Karşılaştır (~/.lunaruav/cache)',
          diffs,
        },
      })
    } catch (e) {
      set({
        error: isUiError(e)
          ? e
          : { code: 'cacheError', messageTr: 'Önbellek karşılaştırılamadı', detail: String(e) },
      })
    }
  },

  onExternalChange: (name: string, newVal: number) => {
    const params = get().params.map((p) => (p.name === name ? { ...p, value: newVal } : p))
    const externalChanges = {
      ...get().externalChanges,
      [name]: Date.now(),
    }
    set({ params, externalChanges })
  },

  handleParamEvent: (e: UiEvent) => {
    switch (e.type) {
      case 'paramProgress':
        set({
          isPulling: true,
          pullStatus: { status: 'pulling', received: e.received, total: e.total },
        })
        break
      case 'paramPullComplete':
        set({
          isPulling: false,
          pullStatus: { status: 'complete', total: e.total },
        })
        void get().refresh()
        break
      case 'paramPullIncomplete':
        set({
          isPulling: false,
          pullStatus: {
            status: 'incomplete',
            received: get().params.length,
            total: get().params.length + e.missing.length,
            missing: e.missing,
          },
        })
        void get().refresh()
        break
      case 'paramChanged': {
        const { name, new: newVal, source } = e
        const params = get().params.map((p) =>
          p.name === name ? { ...p, value: newVal, rawF32: newVal } : p,
        )
        const externalChanges =
          source === 'external'
            ? { ...get().externalChanges, [name]: Date.now() }
            : get().externalChanges
        set({ params, externalChanges })
        break
      }
      case 'externalParamChange':
        break
    }
  },

  reset: () => {
    set({
      params: [],
      pullStatus: { status: 'idle' },
      failsafeIssues: [],
      draftValues: {},
      externalChanges: {},
      rebootRequiredParams: [],
      writeResults: {},
      searchQuery: '',
      activeFilter: 'all',
      selectedParamName: null,
      isPulling: false,
      isWriting: false,
      diffDialog: initialDiffState,
      error: null,
    })
  },
}))
