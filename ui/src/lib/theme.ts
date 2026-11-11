import { getCurrentWindow } from '@tauri-apps/api/window'
import { isTauri } from '@/lib/tauri'

export type Theme = 'light' | 'dark'

const STORAGE_KEY = 'lunaruav.theme'

/** Saved theme, or dark (user decision 11 Nov 2026: QGC-like dark default; light in Settings). */
export function loadTheme(): Theme {
  try {
    return localStorage.getItem(STORAGE_KEY) === 'light' ? 'light' : 'dark'
  } catch {
    return 'dark'
  }
}

/** Apply the theme to the page and the native window title bar, and remember it. */
export function applyTheme(theme: Theme): void {
  document.documentElement.dataset.theme = theme
  document.documentElement.style.colorScheme = theme
  try {
    localStorage.setItem(STORAGE_KEY, theme)
  } catch {
    // Storage unavailable: theme still applies for this session.
  }
  if (isTauri()) {
    getCurrentWindow()
      .setTheme(theme)
      .catch(() => {
        // Title bar theming is cosmetic; ignore platforms that do not support it.
      })
  }
}
