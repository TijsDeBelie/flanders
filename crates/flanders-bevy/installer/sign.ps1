# Signs Windows programs, so that Windows says who made them instead of warning about an unknown publisher.
#
#   ./crates/flanders-bevy/installer/sign.ps1 Flanders.exe flanders-bevy.exe
#
# It needs a code signing certificate, as two secrets of the repository (Settings, Secrets and variables, Actions):
#   WINDOWS_CERTIFICATE           the .pfx file as base64: [Convert]::ToBase64String([IO.File]::ReadAllBytes('certificate.pfx'))
#   WINDOWS_CERTIFICATE_PASSWORD  its password
# Without them it signs nothing and says so: releases go on as they are. A certificate whose key stays with the
# company that sells it (most new ones) has no .pfx: then their own signing tool takes the place of the call below.
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Files)
$ErrorActionPreference = 'Stop'

if (-not $env:WINDOWS_CERTIFICATE) {
    Write-Output "No WINDOWS_CERTIFICATE: $($Files -join ', ') not signed."
    return
}
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $signtool) { throw 'signtool.exe is missing: install the Windows SDK' }
$certificate = Join-Path ([IO.Path]::GetTempPath()) "flanders-$([Guid]::NewGuid()).pfx"
try {
    [IO.File]::WriteAllBytes($certificate, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE))
    # (with the time of signing: the signature stays good after the certificate has run out)
    & $signtool.FullName sign /fd SHA256 /td SHA256 /tr http://timestamp.digicert.com /d Flanders `
        /f $certificate /p $env:WINDOWS_CERTIFICATE_PASSWORD @Files
    if ($LASTEXITCODE -ne 0) { throw "signtool failed with exit code $LASTEXITCODE" }
    & $signtool.FullName verify /pa @Files
    if ($LASTEXITCODE -ne 0) { throw 'The signature was not accepted' }
} finally {
    Remove-Item -Force -ErrorAction SilentlyContinue $certificate
}
