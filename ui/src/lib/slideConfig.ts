/** SlideToConfirm keyboard hold duration (DESIGN.md §8). */
export const HOLD_MS = 1500

let holdMs = HOLD_MS

export function slideHoldMs(): number {
  return holdMs
}

/** Tests only: shorten the keyboard hold so dialogs can be confirmed quickly. */
export function setSlideHoldMsForTests(ms: number): void {
  holdMs = ms
}
