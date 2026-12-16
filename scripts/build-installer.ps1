param(
    # Use the existing target\release binary instead of running cargo build.
    [switch]$SkipBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot

function Find-Iscc {
    $cmd = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
    if ($cmd -and $cmd.CommandType -eq 'Application' -and (Test-Path -LiteralPath $cmd.Source)) {
        return $cmd.Source
    }

    $roots = @(
        ${env:ProgramFiles(x86)},
        $env:ProgramFiles,
        $(if ($env:LocalAppData) { Join-Path $env:LocalAppData 'Programs' } else { $null })
    ) | Where-Object { $_ }

    foreach ($root in $roots) {
        $candidate = Join-Path $root 'Inno Setup 6\ISCC.exe'
        if (Test-Path -LiteralPath $candidate) {
            return $candidate
        }
    }

    return $null
}

function Get-LunarGcsVersion {
    $metaJson = & cargo metadata --no-deps --format-version 1 | Out-String
    if ($LASTEXITCODE -ne 0) {
        throw "cargo metadata failed with exit code $LASTEXITCODE."
    }

    $meta = $metaJson | ConvertFrom-Json
    $pkg = $meta.packages | Where-Object { $_.name -eq 'lunar-gcs' } | Select-Object -First 1
    if (-not $pkg -or -not $pkg.version) {
        throw 'Could not find lunar-gcs package version in cargo metadata output.'
    }

    return [string]$pkg.version
}

# Third-party driver packages bundled as separate components of the installer (never committed
# to git; they keep their own licenses). Pinned to a commit and verified by SHA-256.
$MissionPlannerCommit = '28914b80e7e70ae8bed173c2a3252ca9e3698d53'
$DriverPackages = @(
    @{
        Dir   = 'stm32-dfu'
        # STM32 ROM bootloader (DFU, VID_0483&PID_DF11) bound to the inbox WinUSB driver.
        # WHQL-signed by Microsoft. License: STMicroelectronics SLA0048 (text inside the .inf).
        Files = @(
            @{ Name = 'STM32Bootloader.inf'; Sha256 = 'e57fac78c1caee0d3a671410d083047fbbaa1f92b41a794a734f33c78ef377ce' },
            @{ Name = 'stm32bootloader.cat'; Sha256 = '2f597c783b5e169acb426f13da0107a020ab1e2084fd63e94c953e30c3aade38' }
        )
        Notice = @(
            'STM32 Bootloader (DFU) driver package - STMicroelectronics.',
            'Binds the STM32 ROM DFU bootloader (USB VID_0483 PID_DF11) to the Windows WinUSB driver,',
            'needed only to flash or recover a flight controller in DFU mode.',
            'Copyright (c) STMicroelectronics. Distributed under STMicroelectronics license SLA0048;',
            'the full license text and disclaimer are reproduced at the top of STM32Bootloader.inf.',
            'This package is a separate work: it is NOT covered by Lunar GCS''s GPL-3.0 license.',
            "Source: https://github.com/ArduPilot/MissionPlanner/tree/$MissionPlannerCommit/Drivers"
        )
    }
)

function Get-DriverPackages {
    $driversRoot = Join-Path $RepoRoot 'installer\windows\drivers'
    foreach ($pkg in $DriverPackages) {
        $dir = Join-Path $driversRoot $pkg.Dir
        if (-not (Test-Path -LiteralPath $dir)) {
            New-Item -ItemType Directory -Path $dir | Out-Null
        }
        foreach ($f in $pkg.Files) {
            $dest = Join-Path $dir $f.Name
            $ok = (Test-Path -LiteralPath $dest) -and
                ((Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash -eq $f.Sha256)
            if (-not $ok) {
                $url = "https://raw.githubusercontent.com/ArduPilot/MissionPlanner/$MissionPlannerCommit/Drivers/$($f.Name)"
                Write-Host "Downloading driver file $($f.Name)..."
                Invoke-WebRequest -Uri $url -OutFile $dest -UseBasicParsing
                $hash = (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash
                if ($hash -ne $f.Sha256) {
                    Remove-Item -LiteralPath $dest -Force
                    throw "SHA-256 mismatch for $($f.Name): got $hash, expected $($f.Sha256)."
                }
            }
        }
        Set-Content -LiteralPath (Join-Path $dir 'NOTICE.txt') -Value $pkg.Notice -Encoding UTF8
    }
}

Push-Location $RepoRoot
try {
    $isccPath = Find-Iscc
    if (-not $isccPath) {
        Write-Error (
            "Inno Setup 6 compiler (ISCC.exe) was not found in PATH or Program Files.`n" +
            "Please install Inno Setup 6 from: https://jrsoftware.org/isdl.php"
        )
        exit 1
    }

    $version = Get-LunarGcsVersion
    Write-Host "Building Lunar GCS v$version installer..."

    if (-not $SkipBuild) {
        & cargo build --release -p lunar-gcs
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release -p lunar-gcs failed with exit code $LASTEXITCODE."
        }
    }

    $exePath = Join-Path $RepoRoot 'target\release\lunaruav-gcs-native.exe'
    if (-not (Test-Path -LiteralPath $exePath)) {
        throw "Expected release binary not found at: $exePath"
    }

    Get-DriverPackages

    $distDir = Join-Path $RepoRoot 'dist'
    if (-not (Test-Path -LiteralPath $distDir)) {
        New-Item -ItemType Directory -Path $distDir | Out-Null
    }

    $issPath = Join-Path $RepoRoot 'installer\windows\lunaruav.iss'
    & $isccPath "/DAppVersion=$version" $issPath
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC.exe failed with exit code $LASTEXITCODE."
    }

    $setupPath = Join-Path $distDir "LunarGCS-$version-setup.exe"
    if (-not (Test-Path -LiteralPath $setupPath)) {
        throw "Installer build finished, but expected output was not found: $setupPath"
    }

    Write-Host "Installer created: $setupPath"
}
finally {
    Pop-Location
}
