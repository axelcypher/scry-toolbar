<#
.SYNOPSIS
  Signs one file (an executable before it goes into the MSI, then the MSI) with signtool.

.DESCRIPTION
  Called by the Tauri bundler as its signCommand, once per file, in the right order: scry.exe
  and scryctl.exe first, the MSI last. Without a certificate (SCRY_SIGN_PFX unset) it signs
  nothing and says so, so unsigned local and CI builds keep working.

  SCRY_SIGN_PFX       path of a .pfx file with the code signing certificate
  SCRY_SIGN_PASSWORD  its password
  SCRY_SIGN_TIMESTAMP RFC 3161 timestamp server (default: http://timestamp.digicert.com)
#>
param([Parameter(Mandatory = $true)][string]$Path)
$ErrorActionPreference = 'Stop'

if (-not $env:SCRY_SIGN_PFX) {
    Write-Host "sign.ps1: no certificate (SCRY_SIGN_PFX), not signed: $Path"
    exit 0
}
if (-not (Test-Path -LiteralPath $env:SCRY_SIGN_PFX)) {
    throw "sign.ps1: SCRY_SIGN_PFX does not exist: $($env:SCRY_SIGN_PFX)"
}

$signtool = (Get-Command signtool.exe -ErrorAction SilentlyContinue).Source
if (-not $signtool) {
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $signtool = Get-ChildItem -Path $kits -Filter signtool.exe -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -like '*\x64\*' } |
        Sort-Object FullName -Descending |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not $signtool) { throw 'sign.ps1: signtool.exe not found (Windows SDK)' }

$timestamp = if ($env:SCRY_SIGN_TIMESTAMP) { $env:SCRY_SIGN_TIMESTAMP } else { 'http://timestamp.digicert.com' }
# An empty password is left out: an empty argument would shift the others in Windows PowerShell.
$arguments = @('sign', '/fd', 'SHA256', '/f', $env:SCRY_SIGN_PFX)
if ($env:SCRY_SIGN_PASSWORD) { $arguments += @('/p', $env:SCRY_SIGN_PASSWORD) }
$arguments += @('/tr', $timestamp, '/td', 'SHA256', '/q', $Path)
& $signtool @arguments
if ($LASTEXITCODE -ne 0) { throw "sign.ps1: signing failed: $Path" }
& $signtool verify /pa /q $Path
if ($LASTEXITCODE -ne 0) { throw "sign.ps1: the signature does not verify: $Path" }
Write-Host "sign.ps1: signed $Path"
