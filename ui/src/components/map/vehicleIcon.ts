/**
 * DOM Marker elements for MapLibre GL
 */

export function createVehicleMarkerElement(): HTMLElement {
  const container = document.createElement('div')
  container.className = 'vehicle-map-marker'
  container.style.width = '36px'
  container.style.height = '36px'
  container.style.position = 'relative'
  container.style.display = 'flex'
  container.style.alignItems = 'center'
  container.style.justifyContent = 'center'
  container.style.pointerEvents = 'none'

  // Outer safety ring / lost indicator
  const ring = document.createElement('div')
  ring.className = 'vehicle-marker-ring'
  ring.style.position = 'absolute'
  ring.style.inset = '0px'
  ring.style.borderRadius = '50%'
  ring.style.border = '2px solid transparent'
  ring.style.transition = 'border-color 0.2s, box-shadow 0.2s'
  container.appendChild(ring)

  // Arrow container that rotates around center (18, 18)
  const arrowContainer = document.createElement('div')
  arrowContainer.className = 'vehicle-marker-arrow'
  arrowContainer.style.width = '36px'
  arrowContainer.style.height = '36px'
  arrowContainer.style.display = 'flex'
  arrowContainer.style.alignItems = 'center'
  arrowContainer.style.justifyContent = 'center'
  arrowContainer.style.transformOrigin = '50% 50%'
  arrowContainer.style.transition = 'transform 0.1s linear'

  // Aircraft SVG: 36px white body, dark outline, heading line ahead
  arrowContainer.innerHTML = `
    <svg width="36" height="36" viewBox="0 0 36 36" fill="none" style="display: block; filter: drop-shadow(0 1px 3px rgba(0,0,0,0.5));">
      <!-- Heading line extending ahead of the nose -->
      <line x1="18" y1="11" x2="18" y2="1" stroke="#0a0d10" stroke-width="2.5" stroke-linecap="round"/>
      <line x1="18" y1="10" x2="18" y2="2" stroke="#ffffff" stroke-width="1.2" stroke-linecap="round"/>
      <!-- Aircraft body: white body with dark outline -->
      <path d="M18 10 L30 31 L18 25 L6 31 Z" fill="#ffffff" stroke="#0a0d10" stroke-width="2" stroke-linejoin="round"/>
      <!-- Pivot / center reference -->
      <circle cx="18" cy="19" r="2" fill="#0055c0"/>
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
      ring.style.borderColor = '#b0121a'
      ring.style.boxShadow = '0 0 10px rgba(176, 18, 26, 0.75)'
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
  container.style.width = '28px'
  container.style.height = '28px'
  container.style.position = 'relative'
  container.style.display = 'flex'
  container.style.alignItems = 'center'
  container.style.justifyContent = 'center'
  container.style.pointerEvents = 'none'

  const badge = document.createElement('div')
  badge.style.width = '24px'
  badge.style.height = '24px'
  badge.style.borderRadius = '50%'
  badge.style.backgroundColor = '#0055c0'
  badge.style.border = '2px solid #ffffff'
  badge.style.boxShadow = '0 1px 3px rgba(0, 0, 0, 0.4)'
  badge.style.color = '#ffffff'
  badge.style.fontFamily = 'monospace'
  badge.style.fontWeight = '700'
  badge.style.fontSize = '11px'
  badge.style.display = 'flex'
  badge.style.alignItems = 'center'
  badge.style.justifyContent = 'center'
  badge.textContent = 'H'

  container.appendChild(badge)
  return container
}
