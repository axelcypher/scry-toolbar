<#
.SYNOPSIS
  Signs one file (an executable before it goes into the MSI, then the MSI) with signtool.

.DESCRIPTION
  Called by the Tauri bundler as its signCommand, once per file, in the right order: scry.exe
  and scryctl.exe first, the MSI last. Without a certificate (SCRY_SIGN_PFX unset) it signs
  nothing and says so, so unsigned local builds keep working; the release workflow refuses to
  publish without one.

  SCRY_SIGN_PFX       path of the .pfx file of the Latinum code signing certificate
  SCRY_SIGN_PASSWORD  its password
  SCRY_SIGN_TIMESTAMP RFC 3161 timestamp server (default: http://timestamp.digicert.com)

  Only the self-issued Latinum certificate that all Latinum apps share is accepted: its public
  part is packaging\latinum-codesign.cer, whose thumbprint docs/installation.md must name
  (docs/releasing.md, "Code signing"). Windows does not trust a self-issued certificate unless the user imports it, so
  `signtool verify /pa` would fail on the runner; the signature is checked with
  Get-AuthenticodeSignature instead (signer thumbprint, an intact signature, a timestamp).
#>
param([Parameter(Mandatory = $true)][string]$Path)
$ErrorActionPreference = 'Stop'

# The bundler starts this script in Windows PowerShell, from release.ps1 running in PowerShell 7
# (the workflows' shell). The child inherits PowerShell 7's PSModulePath, finds its
# Microsoft.PowerShell.Security first and cannot load it, so Get-AuthenticodeSignature below fails
# with CouldNotAutoloadMatchingModule. Load Windows PowerShell's own module explicitly.
if ($PSVersionTable.PSEdition -eq 'Desktop') {
    Import-Module -Name (Join-Path $PSHOME 'Modules\Microsoft.PowerShell.Security\Microsoft.PowerShell.Security.psd1')
}

# The Latinum certificate (CN=Latinum); renewing it means replacing the .cer and the thumbprint in
# docs/installation.md.
$publicCertificate = New-Object Security.Cryptography.X509Certificates.X509Certificate2 (Join-Path $PSScriptRoot 'latinum-codesign.cer')
try { $expectedThumbprint = $publicCertificate.Thumbprint } finally { $publicCertificate.Reset() }
$installation = Join-Path $PSScriptRoot '..\docs\installation.md'
if (-not (Select-String -LiteralPath $installation -SimpleMatch $expectedThumbprint -Quiet)) {
    throw "sign.ps1: docs/installation.md does not name the thumbprint of packaging\latinum-codesign.cer ($expectedThumbprint)"
}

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
# A timestamp server that does not answer gets two more tries; without a timestamp the build
# fails (the signature would end with the certificate).
# signtool reports failures on stderr; with 'Stop', Windows PowerShell 5.1 could turn the first
# line into an exception before the exit code is read, and the retry would never happen.
for ($attempt = 1; ; $attempt++) {
    $ErrorActionPreference = 'Continue'
    & $signtool @arguments
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($code -eq 0) { break }
    if ($attempt -ge 3) { throw "sign.ps1: signing failed: $Path" }
    Write-Host "sign.ps1: signing failed (attempt $attempt of 3), trying again: $Path"
    Start-Sleep -Seconds (5 * $attempt)
}

# Valid where the certificate is trusted (imported into the machine's root and trusted publisher
# stores), UnknownError (untrusted root) where it is not. NotTrusted (the certificate is explicitly
# distrusted, e.g. in the Disallowed store), HashMismatch, NotSigned and the rest fail.
$signature = Get-AuthenticodeSignature -LiteralPath $Path
$problem = if (-not $signature.SignerCertificate) { 'is not signed' }
elseif ($signature.SignerCertificate.Thumbprint -ne $expectedThumbprint) {
    "is signed by $($signature.SignerCertificate.Thumbprint), not by the Latinum certificate $expectedThumbprint (wrong SCRY_SIGN_PFX?)"
}
elseif (@('Valid', 'UnknownError') -notcontains "$($signature.Status)") { "has no intact signature (status $($signature.Status))" }
elseif (-not $signature.TimeStamperCertificate) { 'is signed without a timestamp' }
if ($problem) { throw "sign.ps1: $Path $problem" }
Write-Host "sign.ps1: signed $Path (Latinum $expectedThumbprint, timestamped, status $($signature.Status))"
