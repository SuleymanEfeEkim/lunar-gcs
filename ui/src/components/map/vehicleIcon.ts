/**
 * DOM Marker elements for MapLibre GL
 */

export function createVehicleMarkerElement(): HTMLElement {
  const container = document.createElement('div')
  container.className = 'vehicle-map-marker'
  container.style.width = '40px'
  container.style.height = '40px'
  container.style.position = 'relative'
  container.style.display = 'flex'
  container.style.alignItems = 'center'
  container.style.justifyContent = 'center'
  container.style.pointerEvents = 'none'

  // Outer safety ring / lost indicator
  const ring = document.createElement('div')
  ring.className = 'vehicle-marker-ring'
  ring.style.position = 'absolute'
  ring.style.inset = '2px'
  ring.style.borderRadius = '50%'
  ring.style.border = '2px solid transparent'
  ring.style.transition = 'border-color 0.2s, box-shadow 0.2s'
  container.appendChild(ring)

  // Arrow container that rotates
  const arrowContainer = document.createElement('div')
  arrowContainer.className = 'vehicle-marker-arrow'
  arrowContainer.style.width = '32px'
  arrowContainer.style.height = '32px'
  arrowContainer.style.display = 'flex'
  arrowContainer.style.alignItems = 'center'
  arrowContainer.style.justifyContent = 'center'
  arrowContainer.style.transformOrigin = '50% 50%'
  arrowContainer.style.transition = 'transform 0.1s linear'

  // Arrow SVG pointing up (0 deg = North)
  arrowContainer.innerHTML = `
    <svg width="28" height="28" viewBox="0 0 28 28" fill="none" style="display: block; filter: drop-shadow(0 2px 4px rgba(0,0,0,0.35));">
      <path d="M14 2 L23 23 L14 18 L5 23 Z" fill="#0b57d0" stroke="#ffffff" stroke-width="1.8" stroke-linejoin="round"/>
      <circle cx="14" cy="14" r="2.5" fill="#5ad17f"/>
    </svg>
  `
  container.appendChild(arrowContainer)

  return container
}

export function updateVehicleMarkerElement(
  container: HTMLElement,
  headingDeg: number | null,
  isLost: boolean,
): void {
  const ring = container.querySelector<HTMLElement>('.vehicle-marker-ring')
  const arrow = container.querySelector<HTMLElement>('.vehicle-marker-arrow')

  if (ring) {
    if (isLost) {
      ring.style.borderColor = '#b3141b'
      ring.style.boxShadow = '0 0 12px rgba(179, 20, 27, 0.7)'
    } else {
      ring.style.borderColor = 'transparent'
      ring.style.boxShadow = 'none'
    }
  }

  if (arrow) {
    const angle = headingDeg != null ? headingDeg : 0
    arrow.style.transform = `rotate(${angle}deg)`
  }
}

export function createHomeMarkerElement(): HTMLElement {
  const container = document.createElement('div')
  container.className = 'home-map-marker'
  container.style.width = '30px'
  container.style.height = '30px'
  container.style.position = 'relative'
  container.style.display = 'flex'
  container.style.alignItems = 'center'
  container.style.justifyContent = 'center'
  container.style.pointerEvents = 'none'

  const badge = document.createElement('div')
  badge.style.width = '26px'
  badge.style.height = '26px'
  badge.style.borderRadius = '50%'
  badge.style.backgroundColor = '#1b4975'
  badge.style.border = '2px solid #ffffff'
  badge.style.boxShadow = '0 2px 8px rgba(0, 0, 0, 0.4)'
  badge.style.color = '#ffffff'
  badge.style.fontFamily = 'monospace'
  badge.style.fontWeight = '700'
  badge.style.fontSize = '12px'
  badge.style.display = 'flex'
  badge.style.alignItems = 'center'
  badge.style.justifyContent = 'center'
  badge.textContent = 'H'

  container.appendChild(badge)
  return container
}
