import { fireEvent, waitFor } from '@testing-library/react'
import { expect } from 'vitest'

/** Confirm a SlideToConfirm control the way a keyboard user does (hold Enter). */
export async function confirmSlide(el: HTMLElement): Promise<void> {
  fireEvent.keyDown(el, { key: 'Enter' })
  await waitFor(() => expect(el).toHaveAttribute('data-done', 'true'))
}
