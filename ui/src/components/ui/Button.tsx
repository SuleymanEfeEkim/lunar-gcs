import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from 'react'
import { cn } from '@/lib/utils'

/**
 * DESIGN.md §8 — four button kinds.
 * - primary: the one main action on a screen (info fill)
 * - secondary: most actions
 * - risky: looks secondary, carries a warn/danger icon; the caller must open a confirmation
 * - ghost: quiet (e.g. "Bağlantıyı kes"); still confirms when it matters
 * A disabled button must say why: pass `disabledReason`, it becomes the tooltip.
 */
export type ButtonKind = 'primary' | 'secondary' | 'risky' | 'ghost'

const KIND: Record<ButtonKind, string> = {
  primary: 'bg-info text-white border border-info hover:brightness-110',
  secondary: 'bg-surface text-fg border border-border hover:bg-surface-2',
  risky: 'bg-surface text-fg border border-border hover:bg-surface-2',
  ghost: 'bg-transparent text-fg-muted border border-transparent hover:text-fg hover:bg-surface-2',
}

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  kind?: ButtonKind
  icon?: ReactNode
  /** Shown as tooltip when disabled (required by DESIGN.md when `disabled`). */
  disabledReason?: string
  /** Icon-only button: keep the 44px hit area, label goes to aria-label/title. */
  iconOnly?: boolean
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { kind = 'secondary', icon, disabledReason, iconOnly, className, title, disabled, children, ...rest },
  ref,
) {
  const tooltip = disabled && disabledReason ? disabledReason : title
  return (
    <button
      ref={ref}
      type="button"
      disabled={disabled}
      title={tooltip}
      aria-disabled={disabled || undefined}
      className={cn(
        'inline-flex items-center justify-center gap-2 min-h-touch rounded-ctl text-control font-medium',
        'transition-colors duration-150 cursor-pointer select-none whitespace-nowrap',
        'focus:outline-none focus-visible:ring-2 focus-visible:ring-info focus-visible:ring-offset-1 focus-visible:ring-offset-surface',
        'disabled:opacity-45 disabled:cursor-not-allowed',
        iconOnly ? 'w-11 px-0' : 'px-3',
        KIND[kind],
        className,
      )}
      {...rest}
    >
      {icon}
      {!iconOnly && children}
    </button>
  )
})
