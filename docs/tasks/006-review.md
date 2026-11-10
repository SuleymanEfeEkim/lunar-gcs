# 006 — review round 1 (fix all; same allow-list as 006)

## typecheck
```
src/components/widgets/ValueTile.tsx(39,27): error TS2339: Property 'altM' does not exist on type 'Telemetry'.
src/components/widgets/ValueTile.tsx(39,60): error TS2339: Property 'altM' does not exist on type 'Telemetry'.
src/components/widgets/WidgetLayer.tsx(149,26): error TS6133: 'e' is declared but its value is never read.
src/components/widgets/WidgetLayer.tsx(160,28): error TS6133: 'e' is declared but its value is never read.
src/components/widgets/WidgetLayer.tsx(160,31): error TS6133: 'dir' is declared but its value is never read.
src/components/widgets/WidgetLayer.tsx(160,41): error TS6133: 'delta' is declared but its value is never read.
```n## lint (must be zero warnings)
```
src/components/widgets/ValueTile.tsx:12:14: warning react(only-export-components): Fast refresh only works when a file only exports components. Use a new file to share constants or functions between components.
src/components/map/FlyMap.tsx:68:9: warning react(refs): Cannot access refs during render help: React refs are values that are not needed for rendering. Refs should only be accessed outside of render, such as in event handlers or effects. Accessing a ref value (the `current` property) during render can cause your component not to update as expected
src/components/map/FlyMap.tsx:70:9: warning react(refs): Cannot access refs during render help: React refs are values that are not needed for rendering. Refs should only be accessed outside of render, such as in event handlers or effects. Accessing a ref value (the `current` property) during render can cause your component not to update as expected
```n## failing tests
```
 ❯ src/components/widgets/widgets.test.tsx (5 tests | 2 failed) 180ms
⎯⎯⎯⎯⎯⎯⎯ Failed Tests 2 ⎯⎯⎯⎯⎯⎯⎯
 FAIL  src/components/widgets/widgets.test.tsx > Widget system > edit mode shows the catalog and adding a valueTile increases tile count
AssertionError: expected [ <span …(1)></span>, …(5) ] to have a length of 5 but got 6
- Expected
+ Received
 ❯ src/components/widgets/widgets.test.tsx:51:26
 FAIL  src/components/widgets/widgets.test.tsx > Widget system > removing a widget hides it
AssertionError: expected [ <span …(1)></span>, …(3) ] to have a length of 3 but got 4
- Expected
+ Received
 ❯ src/components/widgets/widgets.test.tsx:65:26
 Test Files  1 failed (1)
      Tests  2 failed | 3 passed (5)
```n## Hints
- Telemetry has no `altM` (see ui/src/lib/telemetry.ts: altRelM, homeAltM). Use only existing fields.
- Unused callback params: drop them or prefix with underscore.
- Do not read ref.current during render: keep the value in state or read it inside effects/handlers.
- Move non-component exports (field lists, formatters) out of ValueTile.tsx into registry.ts or a new widgets/fields.ts.
- Fix code, not assertions, unless the test contradicts the spec.
