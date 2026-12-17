<#
.SYNOPSIS
Builds the Lunar GCS Android native library (arm64-v8a) and packages an APK via Gradle.

.DESCRIPTION
Cross-compiles crates/lunar-gcs as a cdylib using cargo-ndk targeting aarch64-linux-android,
places liblunar_gcs.so under android/app/src/main/jniLibs/arm64-v8a, and runs Gradle to
produce a debug-signed APK.

.EXAMPLE
.\scripts\android\build-apk.ps1
.\scripts\android\build-apk.ps1 -Profile debug
.\scripts\android\build-apk.ps1 -NativeOnly
#>
[CmdletBinding()]
param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "release",
    [switch]$NativeOnly
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$AndroidDir = Join-Path $RepoRoot "android"
$JniLibsDir = Join-Path $AndroidDir "app\src\main\jniLibs"

Push-Location $RepoRoot
try {
    if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
        throw "rustup not found on PATH."
    }

    $targets = & rustup target list --installed
    if ($targets -notcontains "aarch64-linux-android") {
        throw "Missing Rust target 'aarch64-linux-android'. Install with: rustup target add aarch64-linux-android"
    }

    $ndkHelp = & cargo ndk --version 2>$null
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($ndkHelp)) {
        throw "cargo-ndk is required. Install with: cargo install cargo-ndk"
    }

    $sdkRoot = if ($env:ANDROID_HOME) {
        $env:ANDROID_HOME
    } elseif ($env:ANDROID_SDK_ROOT) {
        $env:ANDROID_SDK_ROOT
    } else {
        $null
    }

    if (-not $sdkRoot -or -not (Test-Path $sdkRoot)) {
        throw "ANDROID_HOME or ANDROID_SDK_ROOT must point to an installed Android SDK."
    }

    if (-not $env:ANDROID_NDK_HOME) {
        $ndkParent = Join-Path $sdkRoot "ndk"
        if (Test-Path $ndkParent) {
            $latestNdk = Get-ChildItem $ndkParent -Directory | Sort-Object Name -Descending | Select-Object -First 1
            if ($latestNdk) {
                $env:ANDROID_NDK_HOME = $latestNdk.FullName
                Write-Host "Using Android NDK: $($env:ANDROID_NDK_HOME)"
            }
        }
    }

    if (-not $env:ANDROID_NDK_HOME -or -not (Test-Path $env:ANDROID_NDK_HOME)) {
        throw "ANDROID_NDK_HOME not set and no NDK found under '$sdkRoot\ndk'."
    }

    New-Item -ItemType Directory -Force -Path $JniLibsDir | Out-Null
    # Drop libraries from earlier builds so stale .so files never end up in the APK.
    Get-ChildItem -Path $JniLibsDir -Recurse -Filter *.so -ErrorAction SilentlyContinue |
        Remove-Item -Force

    # --link-libcxx-shared copies libc++_shared.so next to our library: the audio stack (oboe)
    # is C++ and the app cannot load without it (crash at start on the phone).
    $cargoArgs = @("ndk", "-t", "arm64-v8a", "-o", $JniLibsDir, "--link-libcxx-shared", "build", "-p", "lunar-gcs", "--lib")
    if ($Profile -eq "release") {
        $cargoArgs += "--release"
    }

    Write-Host "Building liblunar_gcs.so ($Profile, arm64-v8a)..."
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo ndk build failed with exit code $LASTEXITCODE."
    }

    $libcxx = Join-Path $JniLibsDir "arm64-v8a\libc++_shared.so"
    if (-not (Test-Path $libcxx)) {
        throw "libc++_shared.so missing from $JniLibsDir\arm64-v8a; the APK would crash at start."
    }

    if ($NativeOnly) {
        Write-Host "Native library ready under $JniLibsDir\arm64-v8a\liblunar_gcs.so"
        exit 0
    }

    $gradleTask = if ($Profile -eq "release") { "assembleRelease" } else { "assembleDebug" }
    $gradlew = Join-Path $AndroidDir "gradlew.bat"

    Push-Location $AndroidDir
    try {
        if (Test-Path $gradlew) {
            Write-Host "Running gradlew.bat $gradleTask..."
            & $gradlew $gradleTask
        } elseif (Get-Command gradle -ErrorAction SilentlyContinue) {
            Write-Host "gradlew.bat not found; running system gradle $gradleTask..."
            & gradle $gradleTask
        } else {
            throw "Neither android\gradlew.bat nor system 'gradle' was found."
        }

        if ($LASTEXITCODE -ne 0) {
            throw "Gradle build ($gradleTask) failed with exit code $LASTEXITCODE."
        }
    }
    finally {
        Pop-Location
    }

    $apkDir = Join-Path $AndroidDir "app\build\outputs\apk\$Profile"
    if (Test-Path $apkDir) {
        $apk = Get-ChildItem $apkDir -Filter "*.apk" | Select-Object -First 1
        if ($apk) {
            Write-Host "APK built: $($apk.FullName)"
        }
    }
}
finally {
    Pop-Location
}
