<#
.SYNOPSIS
  Builds the Scry installer: dist\Scry-<version>-windows-x64.msi with scry.exe and scryctl.exe,
  and dist\SHA256SUMS.txt (<version> is the app version, e.g. 0.2.0 or 0.2.0-rc.1).

.DESCRIPTION
  1. builds the user interface (ui\dist, embedded into scry.exe),
  2. builds scryctl.exe and puts it where the bundler expects a sidecar
     (app\binaries\scryctl-<target triple>.exe),
  3. runs the Tauri bundler for the MSI with a configuration overlay: scryctl as external
     binary, packaging\sign.ps1 as signCommand (signs nothing without SCRY_SIGN_PFX), the WiX
     fragment that puts the install folder on PATH, and the MSI version <version>.<build>,
  4. copies the MSI to dist\ under the fixed name Scry-<version>-windows-x64.msi and writes its
     SHA-256 to dist\SHA256SUMS.txt. The release publishes both files under these names; Scry's
     updater looks for exactly them. With -Out, the MSI also goes to that folder as
     Scry-<version>.<build>-windows-x64.msi (with Scry-<version>.<build>-SHA256SUMS.txt), where
     earlier builds stay.

  The build number tells builds of one version apart (Windows Installer versions are numeric:
  0.1.0.<build>) and is shown by the app as "0.1.0 (build <build>)". It is SCRY_BUILD_NUMBER when
  set (the workflows pass git rev-list --count of the commit built, for a release the dev commit
  it was merged from), else `git rev-list --count HEAD`. The script passes it on to the builds of
  scry.exe and scryctl.exe, which embed it (a plain `cargo build` has none and shows the version
  alone).

  The overlay is used only here, so a normal `cargo build` needs no scryctl.exe beforehand.
  Run it from any folder; CARGO_TARGET_DIR is honoured.
#>
param(
    [switch]$SkipUi,
    # A folder that keeps every build (e.g. a share for test builds); SCRY_BUILD_OUT when unset.
    [string]$Out = $env:SCRY_BUILD_OUT
)
# Native programs write warnings to stderr; in Windows PowerShell 5.1 'Stop' would turn them into
# errors. Steps are checked by their exit code instead, file operations with -ErrorAction Stop.
$ErrorActionPreference = 'Continue'

$root = Split-Path -Parent $PSScriptRoot
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }

function Invoke-Step([string]$What, [scriptblock]$Do) {
    Write-Host "== $What"
    & $Do
    if ($LASTEXITCODE -ne 0) { throw "$What failed (exit code $LASTEXITCODE)" }
}

if (-not $SkipUi) {
    Push-Location (Join-Path $root 'ui')
    try {
        Invoke-Step 'user interface: npm ci' { npm ci --no-audit --no-fund }
        Invoke-Step 'user interface: build' { npm run build }
    } finally { Pop-Location }
}

# The version of the MSI: the numeric part of the app version and the build number.
$appVersion = (Get-Content -Raw -ErrorAction Stop (Join-Path $root 'app\tauri.conf.json') | ConvertFrom-Json).version
if ($appVersion -notmatch '^(\d+)\.(\d+)\.(\d+)') { throw "app\tauri.conf.json has no version like 1.2.3: $appVersion" }
$core = "$($Matches[1]).$($Matches[2]).$($Matches[3])"
if ($env:SCRY_BUILD_NUMBER) {
    $raw = $env:SCRY_BUILD_NUMBER
} else {
    # The same count as the workflows' test builds (docs/releasing.md).
    $raw = git -C $root rev-list --count HEAD
    if ($LASTEXITCODE -ne 0) { throw 'git rev-list --count HEAD failed; set SCRY_BUILD_NUMBER' }
}
$build = 0
if (-not [int]::TryParse("$raw".Trim(), [ref]$build)) { throw "the build number is not a number: $raw" }
# The fourth field of a Windows Installer version is at most 65535; 0 would mean a local build.
if ($build -lt 1 -or $build -gt 65535) { throw "the build number must be 1-65535, not $build" }
$version = "$core.$build"
Write-Host "== version $appVersion (build $build), MSI $version"
# scry.exe and scryctl.exe embed the number (option_env! in scry-common); restored at the end.
$previousBuild = $env:SCRY_BUILD_NUMBER
$env:SCRY_BUILD_NUMBER = "$build"
try {
    Invoke-Step 'scryctl' { cargo build --release --locked -p scry-cli --manifest-path (Join-Path $root 'Cargo.toml') }
    $triple = ((rustc -vV) | Where-Object { $_ -like 'host:*' }) -replace '^host:\s*', ''
    if (-not $triple) { throw 'cannot read the target triple from rustc -vV' }
    $binaries = Join-Path $root 'app\binaries'
    New-Item -ItemType Directory -Force $binaries -ErrorAction Stop | Out-Null
    Copy-Item -Force -ErrorAction Stop (Join-Path $target 'release\scryctl.exe') (Join-Path $binaries "scryctl-$triple.exe")

    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force $dist -ErrorAction Stop | Out-Null

    $sign = Join-Path $root 'packaging\sign.ps1'
    $overlay = [ordered]@{
        build  = @{ beforeBuildCommand = '' }
        bundle = [ordered]@{
            externalBin = @('binaries/scryctl')
            windows     = [ordered]@{
                # The object form: the bundler passes each argument as it is (a string would be split
                # and its quotes kept).
                signCommand = [ordered]@{
                    cmd  = 'powershell'
                    args = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $sign, '%1')
                }
                wix         = [ordered]@{
                    version       = $version
                    fragmentPaths = @((Join-Path $root 'packaging\wix\path.wxs'))
                    componentRefs = @('ScryOnPath')
                }
            }
        }
    } | ConvertTo-Json -Depth 6
    $config = Join-Path ([IO.Path]::GetTempPath()) "scry-release-$PID.json"
    # Without a byte order mark: Windows PowerShell's Set-Content would write one.
    [IO.File]::WriteAllText($config, $overlay)

    Push-Location (Join-Path $root 'app')
    try {
        Invoke-Step 'scry.exe and the MSI' { npx --prefix ../ui tauri build --ci --bundles msi --config $config }
    } finally {
        Pop-Location
        Remove-Item -Force $config -ErrorAction SilentlyContinue
    }

    $msi = Get-ChildItem (Join-Path $target 'release\bundle\msi') -Filter '*.msi' |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $msi) { throw 'the bundler wrote no MSI' }
    # The name the updater expects in a release (scry_update::release::installer_name).
    $name = "Scry-$appVersion-windows-x64.msi"
    # dist\ holds the latest build only (CI uploads it as it is).
    Get-ChildItem $dist -Filter '*.msi' | Remove-Item -Force -ErrorAction Stop
    Copy-Item -Force -ErrorAction Stop $msi.FullName (Join-Path $dist $name)
    $hash = (Get-FileHash -Algorithm SHA256 (Join-Path $dist $name)).Hash.ToLowerInvariant()
    $sums = "$hash  $name`n"
    [IO.File]::WriteAllText((Join-Path $dist 'SHA256SUMS.txt'), $sums)
    Write-Host "== done: $(Join-Path $dist $name)"
    if ($Out) {
        New-Item -ItemType Directory -Force $Out -ErrorAction Stop | Out-Null
        # Builds of one version stay apart by the build number.
        $kept = "Scry-$version-windows-x64.msi"
        Copy-Item -Force -ErrorAction Stop (Join-Path $dist $name) (Join-Path $Out $kept)
        [IO.File]::WriteAllText((Join-Path $Out "Scry-$version-SHA256SUMS.txt"), "$hash  $kept`n")
        Write-Host "   also: $(Join-Path $Out $kept)"
    }
    Write-Host "   sha256 $hash"
} finally {
    $env:SCRY_BUILD_NUMBER = $previousBuild
}
