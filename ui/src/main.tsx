import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import '@/i18n'
import { applyTheme, loadTheme } from '@/lib/theme'
import '@fontsource-variable/inter'
import './index.css'
import App from './App.tsx'

applyTheme(loadTheme())

// Hide the browser's own context menu ("Inspect", "Reload"…): this is a desktop app.
// Text fields keep it (copy/paste); app components with their own right-click menus
// (e.g. the map's "go here") call preventDefault themselves and are unaffected.
window.addEventListener('contextmenu', (e) => {
  const target = e.target as HTMLElement | null
  const editable = target?.closest('input, textarea, [contenteditable="true"]')
  if (!editable) e.preventDefault()
})

const root = document.getElementById('root')
if (!root) throw new Error('#root element missing')

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
