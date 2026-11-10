import { beforeEach, describe, expect, it } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import App from './App'
import i18n from './i18n'
import en from './i18n/locales/en.json'
import tr from './i18n/locales/tr.json'

describe('App shell', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
  })

  it('renders 7 tabs and the fly tab is selected by default', () => {
    render(<App />)

    const tabs = screen.getAllByRole('tab')
    expect(tabs).toHaveLength(7)

    expect(tabs[0]).toHaveAttribute('aria-selected', 'true')
    for (let i = 1; i < tabs.length; i++) {
      expect(tabs[i]).toHaveAttribute('aria-selected', 'false')
    }

    const heading = screen.getByRole('heading', { level: 1, name: tr.pages.fly.title })
    expect(heading).toBeInTheDocument()
  })

  it('clicking params tab shows the params page heading', () => {
    render(<App />)

    const paramsTab = screen.getByRole('tab', { name: tr.tabs.params })
    fireEvent.click(paramsTab)

    expect(paramsTab).toHaveAttribute('aria-selected', 'true')
    const heading = screen.getByRole('heading', { level: 1, name: tr.pages.params.title })
    expect(heading).toBeInTheDocument()
  })

  it('top bar shows the not-connected text', () => {
    render(<App />)

    expect(screen.getByText(tr.topbar.notConnected)).toBeInTheDocument()
  })

  it('tr.json and en.json have exactly the same (deep) key set', () => {
    const getDeepKeys = (obj: Record<string, unknown>, prefix = ''): string[] => {
      return Object.entries(obj).flatMap(([key, value]) => {
        const path = prefix ? `${prefix}.${key}` : key
        if (value !== null && typeof value === 'object' && !Array.isArray(value)) {
          return getDeepKeys(value as Record<string, unknown>, path)
        }
        return [path]
      })
    }

    const trKeys = getDeepKeys(tr).sort()
    const enKeys = getDeepKeys(en).sort()
    expect(trKeys).toEqual(enKeys)
  })

  it('allows navigating tabs with ArrowDown and ArrowUp keys', () => {
    render(<App />)

    const tabs = screen.getAllByRole('tab')
    expect(tabs[0]).toHaveAttribute('aria-selected', 'true')

    fireEvent.keyDown(tabs[0], { key: 'ArrowDown' })
    expect(tabs[1]).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('heading', { level: 1, name: tr.pages.plan.title })).toBeInTheDocument()

    fireEvent.keyDown(tabs[1], { key: 'ArrowUp' })
    expect(tabs[0]).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('heading', { level: 1, name: tr.pages.fly.title })).toBeInTheDocument()
  })

  it('allows switching language and theme in settings', async () => {
    render(<App />)

    const settingsTab = screen.getByRole('tab', { name: tr.tabs.settings })
    fireEvent.click(settingsTab)

    expect(screen.getByRole('heading', { level: 1, name: tr.pages.settings.title })).toBeInTheDocument()

    const langSelect = screen.getByLabelText(tr.settings.language)
    fireEvent.change(langSelect, { target: { value: 'en' } })
    expect(document.documentElement.lang).toBe('en')
    expect(screen.getByRole('heading', { level: 1, name: en.pages.settings.title })).toBeInTheDocument()

    const themeSelect = screen.getByLabelText(en.settings.theme)
    fireEvent.change(themeSelect, { target: { value: 'dark' } })
    expect(document.documentElement.dataset.theme).toBe('dark')
  })
})
