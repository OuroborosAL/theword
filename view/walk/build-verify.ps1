<#
.SYNOPSIS
  One-shot verify for theword_walk: sync + blood check + release build + headless smoke + log assertions.

.DESCRIPTION
  Runs, in order:
    1. view\walk\sync-to-engine.ps1            (copy Blood, scene, root *.mat, asset folders to the engine)
    2. blood check theword_walk.main            (must exit 0)
    3. blood build --release -o build\theword_walk.exe
    4. headless smoke run with BONES_HEADLESS=1, a fresh BONES_SAVE dir, the chosen script and frames
    5. log assertions: exit code 0, no `mistake:` / `walk: missing`, required lines present
  Exits non-zero on the first failed step.

.PARAMETER Engine
  Bones engine checkout (contains workspace.blood). Default C:\World\bones-games-engine.

.PARAMETER GameName
  Game folder under games\. Default theword_walk.

.PARAMETER Script
  Input script for the headless run. Default <Engine>\build\theword_walk_stage3.script if it exists.

.PARAMETER Frames
  Frames for the headless run. Default 900.

.PARAMETER Tag
  Name prefix for the produced png/log. Default theword_walk_buildverify.

.PARAMETER SkipBuild
  Skip sync + check + build; only run the smoke and the assertions on the current exe.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File view\walk\build-verify.ps1
#>
[CmdletBinding()]
param(
  [string]$Engine = 'C:\World\bones-games-engine',
  [string]$GameName = 'theword_walk',
  [string]$Script = '',
  [int]$Frames = 900,
  [string]$Tag = 'theword_walk_buildverify',
  [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$walkDir = $PSScriptRoot
$exe     = Join-Path $Engine "build\$GameName.exe"
$shot    = Join-Path $Engine "build\$Tag.png"
$log     = Join-Path $Engine "build\$Tag.log"
$fails   = 0

function Fail([string]$msg) {
  Write-Host "FAIL: $msg" -ForegroundColor Red
  $script:fails++
}

if (-not $SkipBuild) {
  Write-Host '==> [1/4] sync-to-engine.ps1' -ForegroundColor Cyan
  & powershell -ExecutionPolicy Bypass -File (Join-Path $walkDir 'sync-to-engine.ps1')
  if ($LASTEXITCODE -ne 0) { throw "sync-to-engine.ps1 failed (exit $LASTEXITCODE)" }

  Push-Location $Engine
  try {
    Write-Host '==> [2/4] blood check' -ForegroundColor Cyan
    blood check "${GameName}.main"
    if ($LASTEXITCODE -ne 0) { throw 'blood check failed' }

    Write-Host '==> [3/4] blood build (release)' -ForegroundColor Cyan
    blood build "${GameName}.main" --release -o "build\$GameName.exe"
    if ($LASTEXITCODE -ne 0) { throw 'blood build failed' }
  }
  finally { Pop-Location }
}

if (-not (Test-Path $exe)) { throw "exe not found: $exe (run without -SkipBuild)" }
if ($Script -eq '') {
  # stage1_regress covers roll / light / heavy / jump; stage3 covers the dungeon.
  # Pick one by the frame count so a 900 frame smoke checks the action set.
  $name = if ($Frames -ge 6400) { 'theword_walk_stage3.script' } else { 'theword_walk_stage1_regress.script' }
  $candidate = Join-Path $Engine "build\$name"
  if (-not (Test-Path $candidate)) { $candidate = Join-Path $Engine 'build\theword_walk_stage3.script' }
  $Script = if (Test-Path $candidate) { $candidate } else { '' }
}

$save = Join-Path $env:TEMP ("${GameName}_verify_" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $save | Out-Null

Write-Host "==> [4/4] headless smoke: $Frames frames, script: $(if ($Script) { $Script } else { '(none)' })" -ForegroundColor Cyan
Push-Location $Engine
try {
  $env:BONES_HEADLESS = '1'
  $env:BONES_FRAMES   = "$Frames"
  $env:BONES_SAVE     = $save
  $env:BONES_SHOT     = $shot
  if ($Script) { $env:BONES_SCRIPT = $Script } else { Remove-Item Env:BONES_SCRIPT -ErrorAction SilentlyContinue }
  # Start-Process + stderr redirect (like sync-to-engine.ps1): `& exe 2> log` under
  # $ErrorActionPreference='Stop' aborts the script on the first stderr line in PowerShell 5.1.
  if (Test-Path $log) { Remove-Item $log -Force }
  $p = Start-Process $exe -WorkingDirectory $Engine -RedirectStandardError $log -PassThru -WindowStyle Hidden
  # Touch Handle before waiting: in Windows PowerShell 5.1 Process.ExitCode is empty
  # when the handle was not cached before the process exits.
  $null = $p.Handle
  $limitMs = [Math]::Max(120000, $Frames * 120)
  $finished = $p.WaitForExit($limitMs)
  if (-not $finished) {
    try { $p.Kill() } catch {}
    Fail "headless run did not finish in $([math]::Round($limitMs / 1000)) s"
  } else {
    $p.Refresh()
    $code = $p.ExitCode
    Write-Host "    exit code: $code"
    if ($code -ne 0) { Fail "headless run exit code $code" }
  }
}
finally { Pop-Location }
Remove-Item $save -Recurse -Force -ErrorAction SilentlyContinue

if (-not (Test-Path $shot)) { Fail "screenshot missing: $shot" }
if (-not (Test-Path $log))  { Fail "log missing: $log" }
else {
  $mistakes = (Select-String -Path $log -Pattern 'mistake:' -ErrorAction SilentlyContinue | Measure-Object).Count
  $missing  = (Select-String -Path $log -Pattern 'walk: missing' -ErrorAction SilentlyContinue | Measure-Object).Count
  if ($mistakes -ne 0) { Fail "log has $mistakes 'mistake:' lines (expected 0)" }
  if ($missing  -ne 0) { Fail "log has $missing 'walk: missing' lines (expected 0)" }

  $required = @('walk: tick=1 ', 'walk: sfx taught total=11')
  if ($Frames -ge 900) { $required += @('walk: roll start', 'walk: light swing combo=1', 'walk: heavy swing cost=24.0', 'walk: jump land') }
  if ($Frames -ge 6400) {
    $required += @('walk: maze foe 0 at', 'walk: lock on maze foe 6', 'walk: chest open', 'walk: maze reset', 'walk: rested at bonfire')
  }
  foreach ($needle in $required) {
    $hits = (Select-String -Path $log -Pattern ([regex]::Escape($needle)) -ErrorAction SilentlyContinue | Measure-Object).Count
    if ($hits -lt 1) { Fail "log missing required line: $needle" }
    else { Write-Host "    ok: $needle ($hits)" }
  }
}

Write-Host "==> screenshot: $shot"
Write-Host "==> log:        $log"
if ($fails -gt 0) {
  Write-Host "==> BUILD-VERIFY FAILED: $fails failure(s)" -ForegroundColor Red
  exit 1
}
Write-Host '==> BUILD-VERIFY PASS' -ForegroundColor Green
exit 0
