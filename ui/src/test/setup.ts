import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'
import '@/i18n'
import { setSlideHoldMsForTests } from '@/lib/slideConfig'

// Keyboard-hold confirmation is 1.5 s in the app; tests confirm quickly.
setSlideHoldMsForTests(15)

// Vitest globals are off, so Testing Library cannot register its auto-cleanup.
afterEach(() => {
  cleanup()
})
