# Builds Belfry-Setup-x64.exe.
#
#   powershell -ExecutionPolicy Bypass -File crates/flanders-bevy/installer/build.ps1
#
# Without -Package it builds the game and packages it with tools/release/bevy-package.mjs (needs
# cargo, node and the assets folder). With -Package it wraps an existing
# flanders-windows-x86_64.tar.gz. Needs Inno Setup 6 (winget install JRSoftware.InnoSetup).
param(
    [string]$Package,
    [string]$Version = $env:FLANDERS_VERSION,
    [string]$Assets,
    [ValidateSet('release', 'fast')][string]$BuildProfile = 'release',
    [string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'

$root = (Resolve-Path "$PSScriptRoot/../../..").Path
if (-not $Version) { $Version = '0.1.0' }
if (-not $Assets) { $Assets = "$root/assets" }
if (-not $OutputDirectory) { $OutputDirectory = "$root/target/installer" }

$compiler = @(
    (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $compiler) { throw 'Inno Setup 6 is not installed: winget install JRSoftware.InnoSetup' }

function Invoke-Checked([string]$Command, [string[]]$Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Command failed with exit code $LASTEXITCODE" }
}

New-Item -ItemType Directory -Force $OutputDirectory | Out-Null
$OutputDirectory = (Resolve-Path $OutputDirectory).Path
$work = Join-Path $OutputDirectory 'work'
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
New-Item -ItemType Directory $work | Out-Null

Push-Location $root
try {
    if (-not $Package) {
        $env:FLANDERS_VERSION = $Version
        Invoke-Checked cargo @('build', '--locked', '--profile', $BuildProfile, '-p', 'flanders-bevy')
        $Package = Join-Path $work 'flanders-windows-x86_64.tar.gz'
        Invoke-Checked node @('tools/release/bevy-package.mjs', "target/$BuildProfile/flanders-bevy.exe",
            "$Assets/flanders-models.glb", $Package)
    }
    Invoke-Checked "$env:SystemRoot\System32\tar.exe" @('-xzf', (Resolve-Path $Package).Path, '-C', $work)
} finally {
    Pop-Location
}
$stage = Join-Path $work 'Flanders'
foreach ($file in 'Belfry.exe', 'Flanders.exe', 'flanders-bevy.exe', 'assets\flanders-models.glb') {
    if (-not (Test-Path (Join-Path $stage $file))) { throw "The package has no $file" }
}
# Windows does not have Microsoft's C++ runtime by itself, so the programs may not need it (.cargo/config.toml).
# (A file that a program needs is named in it with a zero after the name. The release notes name it as well.)
foreach ($file in 'Belfry.exe', 'flanders-bevy.exe') {
    $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Join-Path $stage $file)))
    if ($text -match '(?i)(vcruntime|msvcp)\d+\w*\.dll\0') { throw "$file does not start without $($Matches[0].TrimEnd([char]0))" }
}

# The wizard's pictures: the game's icon and name on the menu's dark brown.
Add-Type -AssemblyName System.Drawing
$icon = "$root\crates\flanders-bevy\assets\flanders.ico"
function New-WizardArt([string]$Path, [int]$Width, [int]$Height, [string]$Title) {
    $bitmap = New-Object System.Drawing.Bitmap $Width, $Height, ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $canvas = [System.Drawing.Graphics]::FromImage($bitmap)
    $canvas.Clear([System.Drawing.Color]::FromArgb(41, 31, 20))
    $canvas.InterpolationMode = 'HighQualityBicubic'
    $canvas.TextRenderingHint = 'AntiAliasGridFit'
    $mark = (New-Object System.Drawing.Icon $icon, 256, 256).ToBitmap()
    $side = [int]($Width * 0.7)
    $top = if ($Title) { [int]($Height * 0.22) } else { [int](($Height - $side) / 2) }
    $canvas.DrawImage($mark, [int](($Width - $side) / 2), $top, $side, $side)
    if ($Title) {
        $font = New-Object System.Drawing.Font 'Georgia', ([single]($Width / 9)), ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
        $ink = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(232, 205, 140))
        $centre = New-Object System.Drawing.StringFormat
        $centre.Alignment = 'Center'
        $area = New-Object System.Drawing.RectangleF 0, ([single]($top + $side + $Height * 0.04)), $Width, ([single]($Height * 0.15))
        $canvas.DrawString($Title, $font, $ink, $area, $centre)
    }
    $bitmap.Save($Path, [System.Drawing.Imaging.ImageFormat]::Bmp)
    $canvas.Dispose()
    $bitmap.Dispose()
}
$art = Join-Path $work 'wizard.bmp'
$smallArt = Join-Path $work 'wizard-small.bmp'
New-WizardArt $art 328 628 'Belfry'
New-WizardArt $smallArt 110 116 ''

Invoke-Checked $compiler @(
    "/DGameVersion=$Version"
    "/DStageDirectory=$stage"
    "/DOutputDirectory=$OutputDirectory"
    "/DGameIcon=$icon"
    "/DWizardArt=$art"
    "/DWizardSmallArt=$smallArt"
    "$PSScriptRoot\flanders.iss"
)
Write-Output "$OutputDirectory\Belfry-Setup-x64.exe"
