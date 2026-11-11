import { create } from 'zustand'

export interface ToastItem {
  id: string
  message: string
  type: 'error' | 'info' | 'success' | 'warn'
  timestamp: number
}

interface ToastStore {
  toasts: ToastItem[]
  showToast: (message: string, type?: ToastItem['type']) => void
  removeToast: (id: string) => void
  clear: () => void
}

export const useToastStore = create<ToastStore>((set) => ({
  toasts: [],
  showToast: (message, type = 'error') => {
    const id = `toast-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`
    set((state) => ({
      toasts: [...state.toasts, { id, message, type, timestamp: Date.now() }],
    }))
    setTimeout(() => {
      set((state) => ({
        toasts: state.toasts.filter((t) => t.id !== id),
      }))
    }, 4500)
  },
  removeToast: (id) =>
    set((state) => ({
      toasts: state.toasts.filter((t) => t.id !== id),
    })),
  clear: () => set({ toasts: [] }),
}))

export const showToast = (message: string, type: ToastItem['type'] = 'error'): void => {
  useToastStore.getState().showToast(message, type)
}
