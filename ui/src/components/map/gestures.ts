export function classifyWheel(
  e: Pick<WheelEvent, 'deltaX' | 'deltaY' | 'deltaMode' | 'ctrlKey'>,
): 'pinch' | 'mouseWheel' | 'pan' {
  if (e.ctrlKey === true) {
    return 'pinch'
  }
  if (
    e.deltaMode === 1 ||
    (e.deltaX === 0 && Math.abs(e.deltaY) >= 50 && Number.isInteger(e.deltaY))
  ) {
    return 'mouseWheel'
  }
  return 'pan'
}
