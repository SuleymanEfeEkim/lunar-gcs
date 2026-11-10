import { Component, type ErrorInfo, type ReactNode } from 'react'

interface Props {
  /** Short name shown in the fallback, e.g. "Eylem çubuğu". */
  name: string
  children: ReactNode
  /** Render nothing instead of the inline fallback (for small overlay parts). */
  silent?: boolean
}

interface State {
  error: Error | null
}

/**
 * Keeps one broken panel from blanking the whole GCS: the map, PFD and top bar must stay
 * alive even if a widget or the action bar throws. Shows a small inline notice with retry.
 */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null }

  static getDerivedStateFromError(error: Error): State {
    return { error }
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error(`[ErrorBoundary:${this.props.name}]`, error, info.componentStack)
  }

  private retry = (): void => {
    this.setState({ error: null })
  }

  render(): ReactNode {
    if (!this.state.error) return this.props.children
    if (this.props.silent) return null
    return (
      <div
        role="alert"
        className="m-2 p-3 rounded-lg bg-danger-bg text-danger text-xs font-semibold flex items-center gap-3 pointer-events-auto"
      >
        <span>
          {this.props.name}: beklenmeyen hata — {this.state.error.message}
        </span>
        <button
          type="button"
          onClick={this.retry}
          className="min-h-touch px-3 rounded bg-surface text-fg border border-border"
        >
          Yeniden dene
        </button>
      </div>
    )
  }
}
