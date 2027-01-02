<#
.SYNOPSIS
Puts LARP-VR Gold into an installed LARP-VR, or takes it out again with -Restore.
.DESCRIPTION
Replaces one file, larp.exe. The official one and your VR settings are copied to gold-backup
first. The first time, the settings in recommended.ini are written into vr_settings.ini, and the
game's hints get the names of your controllers' buttons (bindings.ini). An update leaves your
settings alone. Nothing is downloaded, and no administrator rights are needed.
.PARAMETER Folder
Where LARP-VR is installed. Left out, it is looked for next to this script, then asked for.
.PARAMETER Settings
The VR settings file. Left out, the one LARP-VR uses.
.PARAMETER KeepSettings
Leaves the VR settings as they are.
.PARAMETER Restore
Puts the official larp.exe and the earlier VR settings back.
.PARAMETER Yes
Asks nothing. Stops where it would have asked.
#>
[CmdletBinding()]
param(
    [string]$Folder,
    [string]$Settings = (Join-Path $env:LOCALAPPDATA 'larp\vr_settings.ini'),
    [switch]$KeepSettings,
    [switch]$Restore,
    [switch]$Yes
)
$ErrorActionPreference = 'Stop'
trap { Write-Host ''; Write-Host "Stopped: $($_.Exception.Message)" -ForegroundColor Yellow; exit 1 }
# The oldest LARP-VR whose other files go with this larp.exe.
$Oldest = [version]'0.9.42'
$Needed = 'larp.exe', 'LarpVRLauncher.exe', 'ofxr_ofa.dll', 'D3D12\D3D12Core.dll', 'shader-replace', 'dlss'

function Get-Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }

function Test-LarpVR([string]$Path) {
    if (-not $Path -or -not (Test-Path -LiteralPath $Path -PathType Container)) { return $false }
    foreach ($name in $Needed) {
        if (-not (Test-Path -LiteralPath (Join-Path $Path $name))) { return $false }
    }
    $true
}

function Find-LarpVR {
    $here = $PSScriptRoot
    foreach ($path in @((Split-Path -Parent $here), $here)) {
        if (Test-LarpVR $path) { return $path }
    }
    if ($Yes) { throw 'LARP-VR was not found next to this folder. Name its folder with -Folder.' }
    Write-Host 'Where is LARP-VR installed? It is the folder with LarpVRLauncher.exe in it.'
    for ($i = 0; $i -lt 3; $i++) {
        $path = (Read-Host 'Folder').Trim().Trim('"')
        if (Test-LarpVR $path) { return $path }
        Write-Host 'That folder has no complete LARP-VR in it.'
    }
    throw 'LARP-VR was not found. Install it first, start it once, then run this again.'
}

function Assert-Closed([string]$Path) {
    $open = @(Get-Process -Name 'larp', 'LarpVRLauncher' -ErrorAction SilentlyContinue | Where-Object {
        -not $_.Path -or $_.Path.StartsWith($Path + '\', [StringComparison]::OrdinalIgnoreCase)
    })
    if ($open.Count) { throw 'Close the game and the LARP-VR launcher first, then run this again. The launcher would write its own settings back.' }
}

# The lines of an ini file as they are, with only these keys changed or added.
function Merge-Ini([string[]]$Lines, $Values) {
    $left = [ordered]@{}
    foreach ($key in $Values.Keys) { $left[$key] = $Values[$key] }
    foreach ($line in $Lines) {
        $key = if ($line -match '^\s*([A-Za-z0-9_]+)\s*=') { $Matches[1] } else { $null }
        if ($key -and $Values.Contains($key)) {
            if ($left.Contains($key)) { "$key = $($left[$key])"; $left.Remove($key) }
        } else { $line }
    }
    foreach ($key in $left.Keys) { "$key = $($left[$key])" }
}

function Read-Ini([string]$Path) {
    $values = [ordered]@{}
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line -match '^\s*([A-Za-z0-9_]+)\s*=\s*(.*?)\s*$') { $values[$Matches[1]] = $Matches[2] }
    }
    $values
}

function Write-Lines([string]$Path, [string[]]$Lines) {
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($Path))
    [IO.File]::WriteAllText($Path, (($Lines -join "`r`n") + "`r`n"), (New-Object Text.UTF8Encoding $false))
}

# A half-written larp.exe would not start: copy beside it, check, then swap.
function Copy-Checked([string]$From, [string]$To) {
    $part = "$To.part"
    Copy-Item -LiteralPath $From -Destination $part -Force
    if ((Get-Hash $part) -ne (Get-Hash $From)) { Remove-Item -LiteralPath $part -Force; throw "$To could not be written. Is the disk full?" }
    Move-Item -LiteralPath $part -Destination $To -Force
}

if ($Folder) {
    if (-not (Test-LarpVR $Folder)) { throw "There is no complete LARP-VR in $Folder." }
} else { $Folder = Find-LarpVR }
$Folder = (Resolve-Path -LiteralPath $Folder).ProviderPath.TrimEnd('\')
Assert-Closed $Folder

$exe = Join-Path $Folder 'larp.exe'
$marker = Join-Path $Folder 'gold-version.txt'
$backup = Join-Path $Folder 'gold-backup'
$savedExe = Join-Path $backup 'larp.exe'
$savedIni = Join-Path $backup 'vr_settings.ini'
$bindings = Join-Path $Folder 'bindings.ini'
$was = if (Test-Path -LiteralPath $marker) { Read-Ini $marker } else { [ordered]@{} }
$now = Get-Hash $exe
# An update of the official version may have replaced ours since.
$isGold = $was.Contains('sha256') -and $was['sha256'] -eq $now

if ($Restore) {
    if (-not $was.Contains('sha256')) { throw "LARP-VR Gold is not installed in $Folder." }
    if ($isGold) {
        if (-not (Test-Path -LiteralPath $savedExe)) { throw "The official larp.exe is missing in $backup. Install LARP-VR again to get it back." }
        Copy-Checked $savedExe $exe
    } else { Write-Host 'The official larp.exe is already in place.' }
    if (-not $KeepSettings -and $was['settings'] -eq 'changed' -and (Test-Path -LiteralPath $savedIni)) {
        if (Test-Path -LiteralPath $Settings) { Copy-Item -LiteralPath $Settings -Destination (Join-Path $backup 'vr_settings.gold.ini') -Force }
        Copy-Item -LiteralPath $savedIni -Destination $Settings -Force
        Write-Host 'Your earlier VR settings are back. Those you used last are in gold-backup\vr_settings.gold.ini.'
    }
    if (-not $KeepSettings -and $was['prompts'] -and (Test-Path -LiteralPath $bindings)) {
        Write-Lines $bindings @(Merge-Ini ([IO.File]::ReadAllLines($bindings)) ([ordered]@{ Prompts = $was['prompts'] }))
    }
    Remove-Item -LiteralPath $marker -Force
    Write-Host ''
    Write-Host 'Done: this is the official LARP-VR again. Your saved games were not touched.'
    return
}

$new = Join-Path $PSScriptRoot 'larp.exe'
$sums = Join-Path $PSScriptRoot 'SHA256SUMS.txt'
foreach ($path in $new, $sums) {
    if (-not (Test-Path -LiteralPath $path)) { throw "$([IO.Path]::GetFileName($path)) is missing next to this script. Extract the whole ZIP first." }
}
$hash = Get-Hash $new
if (-not ([IO.File]::ReadAllLines($sums) -match "^$hash\s+\*?larp\.exe\s*$")) { throw 'larp.exe does not match SHA256SUMS.txt. Download the ZIP again.' }
$release = ([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'VERSION.txt'))).Trim()

$official = Join-Path $Folder 'larp-vr-version.txt'
$text = if (Test-Path -LiteralPath $official) { [IO.File]::ReadAllText($official).Trim() } else { '' }
$known = $text -match '^v?(\d+\.\d+\.\d+)'
if (-not $known -or [version]$Matches[1] -lt $Oldest) {
    $name = if ($text) { $text } else { 'unknown' }
    Write-Host "This LARP-VR is version $name. $release needs v$Oldest or newer: update it in its launcher first."
    if ($Yes -or (Read-Host 'Go on anyway? (y/N)') -notmatch '^[yY]') { throw 'Nothing was changed.' }
}

[void][IO.Directory]::CreateDirectory($backup)
if (-not $isGold) {
    Copy-Checked $exe $savedExe
    Write-Host "Kept the official larp.exe ($text) in gold-backup."
}

$changed = $was['settings'] -eq 'changed'
$prompts = $was['prompts']
if (-not $KeepSettings -and -not $was.Contains('sha256')) {
    $lines = @()
    if (Test-Path -LiteralPath $Settings) {
        $lines = [IO.File]::ReadAllLines($Settings)
        Copy-Item -LiteralPath $Settings -Destination $savedIni -Force
        $changed = $true
    }
    $values = Read-Ini (Join-Path $PSScriptRoot 'recommended.ini')
    Write-Lines $Settings @(Merge-Ini $lines $values)
    if (Test-Path -LiteralPath $bindings) {
        $lines = [IO.File]::ReadAllLines($bindings)
        $old = (Read-Ini $bindings)['Prompts']
        if ($old -in 'auto', 'xbox', 'keys') {
            $prompts = $old
            Write-Lines $bindings @(Merge-Ini $lines ([ordered]@{ Prompts = 'quest' }))
        }
    }
    Write-Host "Set $($values.Count) recommended VR settings. Your earlier ones are in gold-backup."
}

Copy-Checked $new $exe
$state = if ($changed) { 'changed' } else { 'kept' }
$about = @("version = $release", "sha256 = $hash", "settings = $state")
if ($prompts) { $about += "prompts = $prompts" }
Write-Lines $marker $about
Write-Host ''
Write-Host "Done: $release is installed. Start LarpVRLauncher.exe as always."
Write-Host 'In the game both grips + X open the menu; "Learn the controls" takes you through them.'
