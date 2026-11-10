import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import '@/i18n'
import { applyTheme, loadTheme } from '@/lib/theme'
import './index.css'
import App from './App.tsx'

applyTheme(loadTheme())

const root = document.getElementById('root')
if (!root) throw new Error('#root element missing')

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
