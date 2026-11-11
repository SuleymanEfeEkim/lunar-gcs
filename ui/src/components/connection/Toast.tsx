import { createPortal } from 'react-dom'
import { AlertTriangle, CheckCircle, Info, X } from 'lucide-react'
import { useToastStore } from '@/lib/toast'
import { cn } from '@/lib/utils'

export function ToastContainer() {
  const toasts = useToastStore((s) => s.toasts)
  const removeToast = useToastStore((s) => s.removeToast)

  if (toasts.length === 0 || typeof document === 'undefined') return null

  return createPortal(
    <div
      className="fixed bottom-4 right-4 z-[9999] flex flex-col gap-2 max-w-sm pointer-events-none select-none"
      role="region"
      aria-label="Bildirimler"
      data-testid="toast-container"
    >
      {toasts.map((toast) => (
        <div
          key={toast.id}
          role="alert"
          data-testid={`toast-${toast.type}`}
          className={cn(
            'pointer-events-auto flex items-start gap-2.5 p-3 rounded-lg shadow-lg text-xs font-medium border bg-surface text-fg transition-[opacity,transform,background-color,border-color,color]',
            toast.type === 'error' && 'border-danger/50 text-danger bg-danger-bg/20 shadow-danger/10',
            toast.type === 'warn' && 'border-warn/50 text-warn bg-warn-bg/20 shadow-warn/10',
            toast.type === 'success' && 'border-ok/50 text-ok bg-ok-bg/20 shadow-ok/10',
            toast.type === 'info' && 'border-info/50 text-info bg-info/10 shadow-info/10',
          )}
        >
          {toast.type === 'error' && (
            <AlertTriangle className="w-4 h-4 text-danger shrink-0 mt-0.5" aria-hidden="true" />
          )}
          {toast.type === 'warn' && (
            <AlertTriangle className="w-4 h-4 text-warn shrink-0 mt-0.5" aria-hidden="true" />
          )}
          {toast.type === 'success' && (
            <CheckCircle className="w-4 h-4 text-ok shrink-0 mt-0.5" aria-hidden="true" />
          )}
          {toast.type === 'info' && (
            <Info className="w-4 h-4 text-info shrink-0 mt-0.5" aria-hidden="true" />
          )}
          <div className="flex-1 leading-snug break-words">{toast.message}</div>
          <button
            type="button"
            onClick={() => removeToast(toast.id)}
            className="p-1 rounded hover:bg-surface-2 text-fg-muted hover:text-fg cursor-pointer transition-colors shrink-0"
            aria-label="Kapat"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      ))}
    </div>,
    document.body,
  )
}
