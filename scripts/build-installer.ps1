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

    & cargo build --release -p lunar-gcs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release -p lunar-gcs failed with exit code $LASTEXITCODE."
    }

    $exePath = Join-Path $RepoRoot 'target\release\lunaruav-gcs-native.exe'
    if (-not (Test-Path -LiteralPath $exePath)) {
        throw "Expected release binary not found at: $exePath"
    }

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
