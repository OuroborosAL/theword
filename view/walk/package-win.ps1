<#
.SYNOPSIS
  Packages theword_walk for Windows: a runnable folder plus a zip, built with the engine's tools\pack-windows.mjs.

.DESCRIPTION
  Inputs (all verified to exist before packing):
    - <Engine>\build\<GameName>.exe       the release build
    - <Engine>\build\SDL3.dll           the SDL3 runtime beside the exe
    - <Engine>\games\<GameName>\assets  the synced assets (scene, city, souls-cast, sounds, ...)
  Outputs:
    - <Engine>\build\release\<Title>\    runnable folder: <Title>.exe, SDL3.dll, assets\, README.txt
    - <Engine>\build\release\<Title>-windows-x64.zip  the same folder zipped by tools\pack-windows.mjs
  The Title must be ASCII letters, digits, space, dot, underscore or dash (pack-windows.mjs rule).

.PARAMETER Engine
  Bones engine checkout. Default C:\World\bones-games-engine.

.PARAMETER GameName
  Game folder under games\. Default theword_walk.

.PARAMETER Title
  Program name on Windows (exe name, window and zip name). Default TheWord.

.PARAMETER Version
  File version written into the exe resources. Default 1.0.

.PARAMETER SkipSync
  Do not call sync-to-engine.ps1 before packing.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File view\walk\package-win.ps1
#>
[CmdletBinding()]
param(
  [string]$Engine  = 'C:\World\bones-games-engine',
  [string]$GameName = 'theword_walk',
  [string]$Title   = 'TheWord',
  [string]$Version = '1.0',
  [switch]$SkipSync
)

$ErrorActionPreference = 'Stop'
$walkDir = $PSScriptRoot
$exeDir  = Join-Path $Engine 'build'
$exe     = Join-Path $exeDir "$GameName.exe"
$sdl     = Join-Path $exeDir 'SDL3.dll'
$assets  = Join-Path $Engine "games\$GameName\assets"
$release = Join-Path $exeDir 'release'
$outDir  = Join-Path $release $Title
$packer  = Join-Path $Engine 'tools\pack-windows.mjs'

if ($Title -notmatch '^[A-Za-z0-9 ._-]+$') { throw "Title must match ^[A-Za-z0-9 ._-]+$ : '$Title'" }
if (-not (Test-Path $Engine))  { throw "engine not found: $Engine" }
if (-not (Test-Path $packer))  { throw "packer not found: $packer" }

if (-not $SkipSync) {
  Write-Host '==> sync-to-engine.ps1' -ForegroundColor Cyan
  & powershell -ExecutionPolicy Bypass -File (Join-Path $walkDir 'sync-to-engine.ps1')
  if ($LASTEXITCODE -ne 0) { throw "sync-to-engine.ps1 failed (exit $LASTEXITCODE)" }
}

foreach ($item in @(@('exe', $exe), @('SDL3.dll', $sdl), @('assets', $assets))) {
  if (-not (Test-Path $item[1])) { throw "$($item[0]) not found: $($item[1])" }
}

New-Item -ItemType Directory -Force -Path $outDir | Out-Null

Write-Host "==> copy runnable folder: $outDir" -ForegroundColor Cyan
Copy-Item $exe (Join-Path $outDir "$Title.exe") -Force
Copy-Item $sdl (Join-Path $outDir 'SDL3.dll') -Force
# The engine's native asset_path maps "games/NAME/assets/FILE" to "<exe dir>/FILE",
# so the assets contents go directly beside the exe (same flat layout as pack-windows.mjs).
if (Test-Path (Join-Path $outDir 'assets')) { Remove-Item (Join-Path $outDir 'assets') -Recurse -Force }
robocopy $assets $outDir /E /R:1 /W:1 /NFL /NDL /NP /XF README.txt | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy assets failed (exit $LASTEXITCODE)" }

$readme = @"
$Title - Windows x64
Run:   "$Title.exe" (double-click)
Files: "$Title.exe", SDL3.dll (must stay beside it), and the game assets
       (scene, models, sounds, fonts) in this same folder.
"@
[System.IO.File]::WriteAllText((Join-Path $outDir 'README.txt'), $readme, (New-Object System.Text.UTF8Encoding($false)))

Write-Host '==> pack-windows.mjs (zip + exe resources)' -ForegroundColor Cyan
$env:VERSION = $Version
Push-Location $Engine
try {
  node $packer $exe $sdl $assets $release $Title 2>&1 | ForEach-Object { Write-Host $_ }
  if ($LASTEXITCODE -ne 0) { throw "pack-windows.mjs failed (exit $LASTEXITCODE)" }
}
finally { Pop-Location }

$zip = Join-Path $release "$($Title -replace ' ','-')-windows-x64.zip"
if (-not (Test-Path $zip)) { throw "zip not found after packing: $zip" }

Write-Host '==> release folder'
Get-ChildItem $outDir | Select-Object Name, Length | Format-Table -AutoSize | Out-String | Write-Host
Write-Host "==> zip: $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 1)) MB)" -ForegroundColor Green
Write-Host '==> PACKAGE OK' -ForegroundColor Green
exit 0
