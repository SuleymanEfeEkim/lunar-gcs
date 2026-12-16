; Lunar GCS — Inno Setup 6 installer script
; Built via scripts/build-installer.ps1 (passes /DAppVersion=<version>).

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

#define AppName "Lunar GCS"
#define AppPublisher "LUNAR UAV"
#define AppURL "https://github.com/SuleymanEfeEkim/lunaruav-gcs"
#define AppExeName "lunaruav-gcs-native.exe"

#ifexist "..\..\crates\lunar-gcs\assets\icon.ico"
  #define HasAppIcon 1
#endif

[Setup]
AppId={{8E7B4F3A-5C21-4B89-9D14-7F3E6A1B2C90}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}
AppUpdatesURL={#AppURL}
DefaultDirName={autopf}\Lunar GCS
DefaultGroupName={#AppName}
AllowNoIcons=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=LunarGCS-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ChangesAssociations=yes
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
#ifdef HasAppIcon
SetupIconFile=..\..\crates\lunar-gcs\assets\icon.ico
#endif
#if VER >= EncodeVer(6, 3, 0)
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#else
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"

[CustomMessages]
english.TaskDriversGroup=Hardware drivers:
english.TaskInstallDrivers=Install the STM32 DFU bootloader driver (firmware recovery; asks for administrator rights)
english.TaskAssocGroup=File associations:
english.TaskAssocFiles=Associate .plan and .param files with Lunar GCS
english.FinishFfmpegNote=Flight controllers with ArduPilot (Cube, Pixhawk, Holybro, Matek...) use the built-in Windows 10/11 USB serial driver; telemetry radio drivers (FTDI, CP210x, CH340) are installed automatically by Windows Update. Live H.264/RTSP video uses FFmpeg from PATH if installed (not bundled).

turkish.TaskDriversGroup=Donanım sürücüleri:
turkish.TaskInstallDrivers=STM32 DFU bootloader sürücüsünü kur (firmware kurtarma; yönetici izni ister)
turkish.TaskAssocGroup=Dosya ilişkilendirmeleri:
turkish.TaskAssocFiles=.plan ve .param dosyalarını Lunar GCS ile aç
turkish.FinishFfmpegNote=ArduPilot uçuş kontrolcüleri (Cube, Pixhawk, Holybro, Matek...) Windows 10/11 yerleşik USB seri sürücüsüyle çalışır; telemetri radyosu sürücüleri (FTDI, CP210x, CH340) Windows Update ile otomatik kurulur. Canlı H.264/RTSP video için sistemde FFmpeg kuruluysa kullanılır (pakete dahil değildir).

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "assocfiles"; Description: "{cm:TaskAssocFiles}"; GroupDescription: "{cm:TaskAssocGroup}"; Flags: unchecked
Name: "installdrivers"; Description: "{cm:TaskInstallDrivers}"; GroupDescription: "{cm:TaskDriversGroup}"

[Files]
Source: "..\..\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "drivers\*"; Excludes: "README.md"; DestDir: "{app}\drivers"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist; Tasks: installdrivers

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\.plan"; ValueType: string; ValueName: ""; ValueData: "LunarGCS.PlanFile"; Flags: uninsdeletevalue; Tasks: assocfiles
Root: HKA; Subkey: "Software\Classes\LunarGCS.PlanFile"; ValueType: string; ValueName: ""; ValueData: "Lunar GCS Mission Plan"; Flags: uninsdeletekey; Tasks: assocfiles
Root: HKA; Subkey: "Software\Classes\LunarGCS.PlanFile\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: assocfiles
Root: HKA; Subkey: "Software\Classes\LunarGCS.PlanFile\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: assocfiles

Root: HKA; Subkey: "Software\Classes\.param"; ValueType: string; ValueName: ""; ValueData: "LunarGCS.ParamFile"; Flags: uninsdeletevalue; Tasks: assocfiles
Root: HKA; Subkey: "Software\Classes\LunarGCS.ParamFile"; ValueType: string; ValueName: ""; ValueData: "Lunar GCS Parameter File"; Flags: uninsdeletekey; Tasks: assocfiles
Root: HKA; Subkey: "Software\Classes\LunarGCS.ParamFile\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: assocfiles
Root: HKA; Subkey: "Software\Classes\LunarGCS.ParamFile\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: assocfiles

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\driver-install.log"

[Code]
function EscapePsSingleQuoted(const S: String): String;
begin
  Result := S;
  StringChangeEx(Result, '''', '''''', True);
end;

function HasInfFiles(const Dir: String): Boolean;
var
  FindRec: TFindRec;
  SearchPath: String;
begin
  Result := False;
  if not DirExists(Dir) then
    Exit;

  SearchPath := AddBackslash(Dir);
  if FindFirst(SearchPath + '*', FindRec) then
  begin
    try
      repeat
        if (FindRec.Name <> '.') and (FindRec.Name <> '..') then
        begin
          if (FindRec.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0 then
          begin
            if HasInfFiles(SearchPath + FindRec.Name) then
            begin
              Result := True;
              Exit;
            end;
          end
          else if CompareText(ExtractFileExt(FindRec.Name), '.inf') = 0 then
          begin
            Result := True;
            Exit;
          end;
        end;
      until not FindNext(FindRec);
    finally
      FindClose(FindRec);
    end;
  end;
end;

procedure InstallBundledDrivers;
var
  DriversDir: String;
  LogFile: String;
  PsCmd: String;
  Params: String;
  ResultCode: Integer;
  Ok: Boolean;
begin
  DriversDir := ExpandConstant('{app}\drivers');
  if not HasInfFiles(DriversDir) then
  begin
    Log('No signed driver packages (.inf) found in "' + DriversDir + '"; skipping driver installation.');
    Exit;
  end;

  LogFile := ExpandConstant('{app}\driver-install.log');
  PsCmd :=
    '$d = ''' + EscapePsSingleQuoted(DriversDir) + '''; ' +
    '$l = ''' + EscapePsSingleQuoted(LogFile) + '''; ' +
    '(''Lunar GCS driver install started: '' + (Get-Date -Format s)) | Out-File -LiteralPath $l -Append -Encoding utf8; ' +
    'Get-ChildItem -LiteralPath $d -Recurse -Filter ''*.inf'' -File | ForEach-Object { ' +
      '(''=== '' + $_.FullName + '' ==='') | Out-File -LiteralPath $l -Append -Encoding utf8; ' +
      '& ($env:SystemRoot + ''\System32\pnputil.exe'') /add-driver $_.FullName /install 2>&1 | Out-File -LiteralPath $l -Append -Encoding utf8; ' +
      '(''ExitCode: '' + $LASTEXITCODE) | Out-File -LiteralPath $l -Append -Encoding utf8 ' +
    '}';

  Params := '-NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -Command "' + PsCmd + '"';

  if IsAdmin then
  begin
    Ok := Exec('powershell.exe', Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end
  else
  begin
    Ok := ShellExec('runas', 'powershell.exe', Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;

  if Ok then
    Log('Driver installation command finished with exit code ' + IntToStr(ResultCode) + '. Log: ' + LogFile)
  else
    Log('Driver installation elevation/launch did not complete (code ' + IntToStr(ResultCode) + ').');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    if WizardIsTaskSelected('installdrivers') then
      InstallBundledDrivers;
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpFinished then
  begin
    WizardForm.FinishedLabel.Caption :=
      WizardForm.FinishedLabel.Caption + #13#10#13#10 +
      CustomMessage('FinishFfmpegNote');
    WizardForm.FinishedLabel.AdjustHeight;
    if WizardForm.RunList.Top < WizardForm.FinishedLabel.Top + WizardForm.FinishedLabel.Height + ScaleY(8) then
      WizardForm.RunList.Top := WizardForm.FinishedLabel.Top + WizardForm.FinishedLabel.Height + ScaleY(8);
  end;
end;
