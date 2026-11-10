# 005 — review round 1 (fix these; same file allow-list as 005)

## typecheck
```
src/components/map/FlyMap.tsx(3,8): error TS1192: Module '"C:/Users/suley/Desktop/LunarUav Framework/node_modules/maplibre-gl/dist/maplibre-gl"' has no default export.
```n## lint (must be warning-free)
```
src/components/fly/CriticalAlertStrip.tsx:22:7: warning react(set-state-in-effect): Calling setState synchronously within an effect can trigger cascading renders help: Effects should synchronize React with external systems. Calling setState synchronously inside an effect starts another render and is usually unnecessary. Derive the value during render, initialize state directly, or update it from the event that caused the change. Use an effect only when synchronizing with an external system.
src/components/map/FlyMap.tsx:138:7: warning react(set-state-in-effect): Calling setState synchronously within an effect can trigger cascading renders help: Effects should synchronize React with external systems. Calling setState synchronously inside an effect starts another render and is usually unnecessary. Derive the value during render, initialize state directly, or update it from the event that caused the change. Use an effect only when synchronizing with an external system.
```n## failing tests
```
 ❯ src/components/pfd/pfd.test.tsx (5 tests | 1 failed) 48ms
 ❯ src/components/fly/fly.test.tsx (8 tests | 1 failed) 108ms
⎯⎯⎯⎯⎯⎯⎯ Failed Tests 2 ⎯⎯⎯⎯⎯⎯⎯
 FAIL  src/components/pfd/pfd.test.tsx > PFD (Primary Flight Display) > renders "VERİ YOK" when rollDeg or pitchDeg is null
TestingLibraryElementError: Found multiple elements with the text: VERİ YOK
 ❯ src/components/pfd/pfd.test.tsx:27:19
 FAIL  src/components/fly/fly.test.tsx > Fly demo panels > CriticalAlertStrip: renders newest danger alert and dismiss hides it
Error: expect(element).not.toBeInTheDocument()
expected document not to contain element, found <span
 ❯ src/components/fly/fly.test.tsx:210:65
 Test Files  2 failed | 1 passed (3)
      Tests  2 failed | 17 passed (19)
```n## Hints
- maplibre-gl 6 has no default export: use `import * as maplibregl from 'maplibre-gl'` or named imports (`import { Map, Marker, ScaleControl } from 'maplibre-gl'`).
- Derive state during render instead of setState inside useEffect (e.g. dismissed alert ids in state, visible alert computed from store + dismissed set).
- Fix the code, not the assertions, unless the test contradicts the task spec.
