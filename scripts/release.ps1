<#
.SYNOPSIS
  Builds the Scry installer: dist\Scry_<version>_x64_en-US.msi with scry.exe and scryctl.exe,
  and dist\SHA256SUMS.txt.

.DESCRIPTION
  1. builds the user interface (ui\dist, embedded into scry.exe),
  2. builds scryctl.exe and puts it where the bundler expects a sidecar
     (app\binaries\scryctl-<target triple>.exe),
  3. runs the Tauri bundler for the MSI with a configuration overlay: scryctl as external
     binary, packaging\sign.ps1 as signCommand (signs nothing without SCRY_SIGN_PFX) and the WiX
     fragment that puts the install folder on PATH,
  4. copies the MSI to dist\ and writes its SHA-256.

  The overlay is used only here, so a normal `cargo build` needs no scryctl.exe beforehand.
  Run it from any folder; CARGO_TARGET_DIR is honoured.
#>
param([switch]$SkipUi)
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

Invoke-Step 'scryctl' { cargo build --release --locked -p scry-cli --manifest-path (Join-Path $root 'Cargo.toml') }
$triple = ((rustc -vV) | Where-Object { $_ -like 'host:*' }) -replace '^host:\s*', ''
if (-not $triple) { throw 'cannot read the target triple from rustc -vV' }
$binaries = Join-Path $root 'app\binaries'
New-Item -ItemType Directory -Force $binaries -ErrorAction Stop | Out-Null
Copy-Item -Force -ErrorAction Stop (Join-Path $target 'release\scryctl.exe') (Join-Path $binaries "scryctl-$triple.exe")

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
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist -ErrorAction Stop | Out-Null
Copy-Item -Force -ErrorAction Stop $msi.FullName $dist
$hash = (Get-FileHash -Algorithm SHA256 (Join-Path $dist $msi.Name)).Hash.ToLowerInvariant()
[IO.File]::WriteAllText((Join-Path $dist 'SHA256SUMS.txt'), "$hash  $($msi.Name)`n")
Write-Host "== done: $(Join-Path $dist $msi.Name)"
Write-Host "   sha256 $hash"
