<#
.SYNOPSIS
Puts LARP-VR Gold into an installed LARP-VR, or takes it out again with -Restore.
.DESCRIPTION
Replaces one file, larp.exe. The official one and your VR settings are copied to gold-backup
first. The first time, the settings in recommended.ini are written into vr_settings.ini, the
game's hints get the names of your controllers' buttons (bindings.ini), and the picture gets a size
that suits your graphics card, if it is larger than that now. An update leaves your settings alone.
Nothing is downloaded, and no administrator rights are needed.
.PARAMETER Folder
Where LARP-VR is installed. Left out, it is looked for next to this script and behind the
shortcuts on your desktop and in the Start menu, then asked for.
.PARAMETER Settings
The VR settings file. Left out, the one LARP-VR uses.
.PARAMETER KeepSettings
Leaves the VR settings and the picture's size as they are.
.PARAMETER Card
The graphics card the picture's size is chosen for. Left out, the one in this computer.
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
    [string[]]$Card,
    [switch]$Restore,
    [switch]$Yes
)
$ErrorActionPreference = 'Stop'
trap { Write-Host ''; Write-Host "Stopped: $($_.Exception.Message)" -ForegroundColor Yellow; exit 1 }
# The oldest LARP-VR whose other files go with this larp.exe.
$Oldest = [version]'0.9.55'
$Needed = 'larp.exe', 'LarpVRLauncher.exe', 'ofxr_ofa.dll', 'D3D12\D3D12Core.dll', 'shader-replace', 'dlss'

function Get-Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }

function Test-LarpVR([string]$Path) {
    if (-not $Path -or -not (Test-Path -LiteralPath $Path -PathType Container)) { return $false }
    foreach ($name in $Needed) {
        if (-not (Test-Path -LiteralPath (Join-Path $Path $name))) { return $false }
    }
    $true
}

# The folders that shortcuts to its launcher lead to.
function Get-Linked {
    $shell = New-Object -ComObject WScript.Shell
    foreach ($place in 'Desktop', 'CommonDesktopDirectory', 'Programs', 'CommonPrograms') {
        $path = [Environment]::GetFolderPath($place)
        if (-not $path) { continue }
        foreach ($link in Get-ChildItem -LiteralPath $path -Filter '*.lnk' -Recurse -Depth 2 -ErrorAction SilentlyContinue) {
            $target = try { $shell.CreateShortcut($link.FullName).TargetPath } catch { '' }
            if ($target -like '*\LarpVRLauncher.exe') { Split-Path -Parent $target }
        }
    }
}

# The window to choose a folder in, or the question for it where there is none.
function Select-Folder {
    try {
        Add-Type -AssemblyName System.Windows.Forms
        $window = New-Object System.Windows.Forms.FolderBrowserDialog -Property @{
            Description = 'Where is LARP-VR installed? Choose the folder with LarpVRLauncher.exe in it.'; ShowNewFolderButton = $false }
        $top = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }
        if ($window.ShowDialog($top) -eq 'OK') { return $window.SelectedPath }
        return ''
    } catch { return (Read-Host 'Folder').Trim().Trim('"') }
}

function Find-LarpVR {
    $here = $PSScriptRoot
    foreach ($path in @((Split-Path -Parent $here), $here)) {
        if (Test-LarpVR $path) { return $path }
    }
    $linked = @(Get-Linked | Where-Object { Test-LarpVR $_ } | Sort-Object -Unique)
    if ($linked.Count -eq 1) {
        Write-Host "LARP-VR is in $($linked[0])."
        return $linked[0]
    }
    if ($Yes) { throw 'LARP-VR was not found. Name its folder with -Folder.' }
    Write-Host 'Where is LARP-VR installed? It is the folder with LarpVRLauncher.exe in it.'
    for ($i = 0; $i -lt 3; $i++) {
        $path = Select-Folder
        if (-not $path) { break }
        if (Test-LarpVR $path) { return $path }
        Write-Host "There is no complete LARP-VR in $path."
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

# How large the picture of one eye may be for a graphics card, with both eyes drawn for real. Tried
# with an RTX 5070 Ti; the others by how fast they are next to it.
$Sizes = '1920x1776', '2304x2144', '2688x2496'
function Get-Size([string[]]$Names) {
    $best = 0
    foreach ($name in $Names) {
        $size = if ($name -match 'RTX\s*(4090|5090)') { 2 }
                elseif ($name -match 'RTX\s*(4080|5080|5070\s*Ti|4070\s*Ti\s*SUPER)|RX\s*(7900|9070\s*XT)') { 1 }
                else { 0 }
        if ($name -match 'Laptop|Mobile') { $size-- }
        $best = [Math]::Max($best, $size)
    }
    $Sizes[$best]
}
function Get-Width([string]$Size) {
    if ($Size -match '^(\d+)x\d+$') { [int]$Matches[1] } elseif ($Size -eq 'default') { 2688 } else { [int]::MaxValue }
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
# The picture's size is in the launcher's settings, and in the game's own once it was started in VR.
$launcherIni = Join-Path (Split-Path -Parent $Settings) 'launcher_env.ini'
$gameIni = Join-Path (Split-Path -Parent $Settings) 'data\*\settings.ini' | Get-Item -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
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
    if (-not $KeepSettings -and $was['settings'] -eq 'new' -and (Test-Path -LiteralPath $Settings)) {
        # There were none before: the official version starts with its own again.
        Move-Item -LiteralPath $Settings -Destination (Join-Path $backup 'vr_settings.gold.ini') -Force
        Write-Host 'The VR settings are in gold-backup\vr_settings.gold.ini now. The official version starts with its own.'
    }
    if (-not $KeepSettings -and $was['settings'] -eq 'changed' -and (Test-Path -LiteralPath $savedIni)) {
        if (Test-Path -LiteralPath $Settings) { Copy-Item -LiteralPath $Settings -Destination (Join-Path $backup 'vr_settings.gold.ini') -Force }
        Copy-Item -LiteralPath $savedIni -Destination $Settings -Force
        Write-Host 'Your earlier VR settings are back. Those you used last are in gold-backup\vr_settings.gold.ini.'
    }
    if (-not $KeepSettings -and $was['prompts'] -and (Test-Path -LiteralPath $bindings)) {
        Write-Lines $bindings @(Merge-Ini ([IO.File]::ReadAllLines($bindings)) ([ordered]@{ Prompts = $was['prompts'] }))
    }
    if (-not $KeepSettings) {
        # The launcher may have written the smaller size into the game's settings since.
        $before = if ($was['game_picture']) { $was['game_picture'] } else { $was['picture'] }
        foreach ($part in @($launcherIni, 'vr_resolution', $was['picture']), @($gameIni, 'resolution', $before)) {
            # Left alone if it was changed since.
            if ($part[2] -and $part[0] -and (Test-Path -LiteralPath $part[0]) -and (Read-Ini $part[0])[$part[1]] -eq $was['picture_now']) {
                Write-Lines $part[0] @(Merge-Ini ([IO.File]::ReadAllLines($part[0])) ([ordered]@{ $part[1] = $part[2] }))
            }
        }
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

$state = if ($was['settings']) { $was['settings'] } else { 'kept' }
$prompts = $was['prompts']
$pictures = [ordered]@{}
foreach ($key in 'picture', 'game_picture', 'picture_now') { if ($was[$key]) { $pictures[$key] = $was[$key] } }
if (-not $KeepSettings -and -not $was.Contains('sha256')) {
    $lines = @()
    if (Test-Path -LiteralPath $Settings) {
        $lines = [IO.File]::ReadAllLines($Settings)
        Copy-Item -LiteralPath $Settings -Destination $savedIni -Force
        $state = 'changed'
    } else { $state = 'new' }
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
    Write-Host "Set $($values.Count) recommended VR settings.$(if ($state -eq 'changed') { ' Your earlier ones are in gold-backup.' })"

    # Screens that only exist in software are listed there too.
    if (-not $Card) { $Card = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | ForEach-Object Name | Where-Object { $_ -match 'NVIDIA|GeForce|AMD|Radeon|Intel' }) }
    $size = Get-Size $Card
    $launcher = if (Test-Path -LiteralPath $launcherIni) { Read-Ini $launcherIni } else { [ordered]@{} }
    $game = if ($gameIni) { Read-Ini $gameIni } else { [ordered]@{} }
    # The game's own counts more than the launcher's, if it is one for VR: nearly as high as wide.
    $own = $game['resolution']
    $forVR = $own -eq 'auto' -or ($own -match '^(\d+)x(\d+)$' -and [int]$Matches[1] -lt 1.25 * [int]$Matches[2])
    # The launcher starts with "auto" when nothing was chosen: as the headset likes it.
    $had = if ($forVR) { $own } elseif ($launcher['vr_resolution']) { $launcher['vr_resolution'] } else { 'auto' }
    # A share of that was chosen by hand.
    $share = if (Test-Path -LiteralPath $savedIni) { (Read-Ini $savedIni)['vr_auto_scale_pct'] } else { $null }
    $chosen = $had -eq 'auto' -and $share -match '^\d+$' -and [int]$share -lt 100
    if (-not $chosen -and (Get-Width $had) -gt (Get-Width $size)) {
        $pictures['picture_now'] = $size
        $theirs = if ($launcher['vr_resolution']) { $launcher['vr_resolution'] } else { 'auto' }
        if ((Get-Width $theirs) -gt (Get-Width $size)) {
            $lines = if (Test-Path -LiteralPath $launcherIni) { [IO.File]::ReadAllLines($launcherIni) } else { @() }
            Write-Lines $launcherIni @(Merge-Ini $lines ([ordered]@{ vr_resolution = $size }))
            $pictures['picture'] = $theirs
        }
        if ($forVR) {
            Write-Lines $gameIni @(Merge-Ini ([IO.File]::ReadAllLines($gameIni)) ([ordered]@{ resolution = $size }))
            $pictures['game_picture'] = $own
        }
        $which = if ($Card) { ($Card -join ' and ') } else { 'your graphics card' }
        Write-Host "Picture size: $size for each eye instead of $had, to suit $which."
        Write-Host 'Not sharp enough, or not smooth enough? Change "VR Output Resolution" in the launcher.'
    }
}

Copy-Checked $new $exe
$about = @("version = $release", "sha256 = $hash", "settings = $state")
if ($prompts) { $about += "prompts = $prompts" }
foreach ($key in $pictures.Keys) { $about += "$key = $($pictures[$key])" }
Write-Lines $marker $about
Write-Host ''
Write-Host "Done: $release is installed. Start LarpVRLauncher.exe as always."
Write-Host 'In the game both grips + X open the menu; "Learn the controls" takes you through them.'
if (-not $Yes -and (Read-Host 'Start the launcher now? (Y/n)') -notmatch '^[nN]') {
    Start-Process -FilePath (Join-Path $Folder 'LarpVRLauncher.exe') -WorkingDirectory $Folder
}
