# Windows USB Drivers for Lunar GCS

**Do not commit driver binaries (`.inf`, `.cat`, `.sys`, `.dll`, `.exe`) to git.**

## Why drivers may or may not be needed

- **Windows 10 / 11 (USB CDC flight controllers):** Modern ArduPilot ChibiOS boards (CubePilot, Pixhawk 6, Matek, Holybro, etc.) expose standard USB CDC serial interfaces. Windows 10 and 11 bind them automatically to the built-in `usbser.sys` driver, so no third-party driver is required for normal telemetry and bootloader serial connections.
- **STM32 DFU / Bootloader mode:** Flashing firmware via STM32 ROM DFU mode (when no ArduPilot serial bootloader is present or during recovery) requires an STM32 DFU / WinUSB driver.
- **Windows 7 / 8 legacy boards:** Legacy PX4 / 3DR FMU v2 boards require a signed CDC `.inf` on Windows 7 and 8.

## How the installer uses this directory

Place each official, signed, redistributable driver package inside its own subfolder:

```text
installer/windows/drivers/
  README.md
  ardupilot-cdc/
    ... (.inf, .cat, etc.)
  stm32-dfu/
    ... (.inf, .cat, .sys/.dll, etc.)
```

When `scripts/build-installer.ps1` runs, `lunaruav.iss` bundles any files found under `installer/windows/drivers/*/` (excluding this `README.md`). During installation, if the USB drivers task is checked (default), the installer runs `pnputil /add-driver <inf> /install` elevated for every `.inf` found and writes output to `<install-dir>\driver-install.log`. If no `.inf` files are present, the step is skipped silently.

## Where to obtain official driver packages

- **ArduPilot / Mission Planner signed USB driver package (legacy CDC `.inf` / `.cat`):**
  Obtained from the official ArduPilot / Mission Planner driver distribution:
  - <https://ardupilot.org/copter/docs/common-loading-firmware-onto-pixhawk.html>
  - <https://github.com/ArduPilot/MissionPlanner/tree/master/Drivers> (verify license and Microsoft WHQL signatures before redistributing)
- **STM32 DFU driver:**
  - **ImpulseRC Driver Fixer** (<https://impulserc.com/pages/downloads>) is **NOT redistributable** — share the link with users for manual DFU driver repair rather than bundling it here.
  - For redistributable DFU drivers, use STMicroelectronics' official signed STM32CubeProgrammer / DfuSe USB driver package (<https://www.st.com/en/development-tools/stm32cubeprog.html>) in accordance with ST's redistribution terms.
