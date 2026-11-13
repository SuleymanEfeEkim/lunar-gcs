# 039a — docs/PLUGINS.md part 1 (manifest, dependencies, permissions, JSON-RPC)

Documentation only, no code changes. Read ONLY these files: `crates/lunar-plugin-host/src/**`, `plugins/ornek-a/**`, `plugins/ornek-b/**`, `docs/SPEC.md` section 4. Document what the code really does; never invent API.

## File you MAY create
`docs/PLUGINS.md` (new). Nothing else.

## Write (Turkish, plain language)
1. Eklenti nedir — separate process, stdin/stdout JSON-RPC; plugins can never change failsafe, geofence, arming or calibration parameters.
2. `plugin.toml` referansı — every field the manifest parser accepts (type, required/optional, example).
3. Bağımlılıklar — by name + semver range, by capability, optional, cycle rejection, start order, what happens when a dependency is disabled or crashes (only what the host code does).
4. İzinler — every permission name the host knows and what it allows.
5. JSON-RPC API — every method and notification in both directions with the exact JSON shape and error codes, taken from the host code.

End the file with a line `<!-- 039b continues here -->`. Stop after writing the file; no cargo command is needed.
