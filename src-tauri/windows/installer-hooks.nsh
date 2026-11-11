; LunarUAV GCS installer hooks (Tauri NSIS bundler).
;
; USB drivers: on Windows 10/11 ArduPilot/ChibiOS flight controllers (Pixhawk, Cube...) use the
; built-in USB CDC driver (usbser.sys); FTDI / CP210x / CH340 telemetry-radio drivers normally
; come from Windows Update. After installing we ask Plug and Play to rescan, so a board or radio
; that is already plugged in gets its driver (from the driver store / Windows Update) without
; re-plugging. No third-party driver files are redistributed here.

!include "x64.nsh"

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "USB cihazları taranıyor (otopilot / telemetri radyosu sürücüleri)..."
  ${If} ${RunningX64}
    ${DisableX64FSRedirection}
  ${EndIf}
  nsExec::ExecToLog '"$WINDIR\System32\pnputil.exe" /scan-devices'
  Pop $0
  ${If} ${RunningX64}
    ${EnableX64FSRedirection}
  ${EndIf}
  DetailPrint "Cihaz taraması tamamlandı (kod: $0)"
!macroend
