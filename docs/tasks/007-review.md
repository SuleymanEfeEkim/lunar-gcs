# 007 — review round 1 (fix; same allow-list as 007, plus ui/src/store/layout.test.ts and ui/src/components/widgets/ValueTile.test.tsx)

## failing tests
```
 ❯ src/store/layout.test.ts (13 tests | 1 failed) 8ms
 ❯ src/components/widgets/ValueTile.test.tsx (13 tests | 1 failed) 47ms
 ❯ src/components/widgets/widgets.test.tsx (5 tests | 4 failed) 200ms
⎯⎯⎯⎯⎯⎯⎯ Failed Tests 6 ⎯⎯⎯⎯⎯⎯⎯
 FAIL  src/store/layout.test.ts > Default Layout Verification > has no overlapping widgets in the default layout at 1280x800
AssertionError: Widgets link-1 and status-1 overlap: expected true to be false // Object.is equality
- Expected
+ Received
 ❯ src/store/layout.test.ts:202:65
 FAIL  src/components/widgets/ValueTile.test.tsx > ValueTile Formats & Decimals > shows YOK for no GPS fix
TestingLibraryElementError: Found multiple elements with the text: YOK
 ❯ src/components/widgets/ValueTile.test.tsx:85:19
 FAIL  src/components/widgets/widgets.test.tsx > Widget system > default layout renders 4 value tiles + security + link + statusText titles
TestingLibraryElementError: Unable to find an element with the text: Değer Kutucuğu. This could be because the text is broken up by multiple elements. In this case, you can provide a function for your text matcher to make your matcher more flexible.
 ❯ src/components/widgets/widgets.test.tsx:30:31
 FAIL  src/components/widgets/widgets.test.tsx > Widget system > edit mode shows the catalog and adding a valueTile increases tile count
AssertionError: expected [] to have a length of 5 but got +0
- Expected
+ Received
 ❯ src/components/widgets/widgets.test.tsx:54:26
 FAIL  src/components/widgets/widgets.test.tsx > Widget system > removing a widget hides it
AssertionError: expected [] to have a length of 3 but got +0
- Expected
+ Received
 ❯ src/components/widgets/widgets.test.tsx:71:26
 FAIL  src/components/widgets/widgets.test.tsx > Widget system > layout persists: after add, a new store instance reading localStorage has the widget
AssertionError: expected null to be truthy
- Expected:
+ Received:
 ❯ src/components/widgets/widgets.test.tsx:148:17
 Test Files  3 failed | 4 passed (7)
      Tests  6 failed | 48 passed (54)
```n## Hints
- Decide per test whether the code or the test is wrong against the 007 spec; fix the code unless the test contradicts the spec.
- Default layout must not overlap at 1280x800 (spec §3).
- GPS tile sublabel for NO_FIX/NO_GPS must be 'YOK' (tr) per spec §4.
- widgets.test.tsx: titles changed in §4 (value tiles show field label, no 'DEĞER KUTUCUĞU'); update queries accordingly.
