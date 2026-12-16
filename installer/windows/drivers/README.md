# Windows USB Drivers for Lunar GCS

**Do not commit driver files (`.inf`, `.cat`, `.sys`, `.dll`, `.exe`) to git.** `scripts/build-installer.ps1`
downloads them at build time into `installer/windows/drivers/<package>/` (ignored by `.gitignore`).

## Which drivers are needed

- **ArduPilot flight controllers on Windows 10 / 11** (CubePilot, Pixhawk, Holybro, Matek, ...): the board is a
  USB CDC serial device and Windows binds it to its built-in `usbser.sys`. No extra driver is needed.
- **FTDI / CP210x / CH340 telemetry radios and USB-serial adapters**: Windows Update installs the vendor
  drivers automatically the first time the device is plugged in.
- **STM32 DFU (ROM bootloader, firmware recovery)**: needs the STM32 DFU driver. This is the only package
  the installer bundles.

## What is bundled

| Package     | Files                                          | Signature              | Source |
|-------------|------------------------------------------------|------------------------|--------|
| `stm32-dfu` | `STM32Bootloader.inf`, `stm32bootloader.cat`   | Microsoft WHQL         | Mission Planner repo, pinned commit |

The build script pins the Mission Planner commit, checks each file's SHA-256 and stops if anything differs.
It also writes a `NOTICE.txt` into the package: the driver is STMicroelectronics software under its own
licence (SLA0048), is not covered by the GPL, and is only shipped alongside Lunar GCS (mere aggregation).

## What is deliberately not bundled

- Mission Planner's ChibiOS / CubePilot / Holybro driver catalogs: they are signed by a self-signed
  certificate, which Windows only trusts on PCs where Mission Planner added it to the root store. Lunar GCS
  never installs root certificates, and these boards don't need them on Windows 10 / 11 anyway.
- ImpulseRC Driver Fixer: not redistributable; link it to users for manual DFU repair instead.

## How the installer uses this directory

If the "Install the STM32 DFU bootloader driver" task is checked, the installer asks for administrator
rights and runs `pnputil /add-driver <inf> /install` for every bundled `.inf`, logging to
`<install-dir>\driver-install.log`. If no `.inf` is present, the step is skipped.
