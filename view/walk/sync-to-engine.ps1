<#
.SYNOPSIS
  把 theword-git/view 真源一键同步到 Bones 引擎的 games/theword_walk 副本。

.DESCRIPTION
  真源：<repo>\view\walk\*.blood 与 <repo>\view\assets\。
  目标：<Engine>\games\theword_walk\（默认 C:\World\bones-games-engine）。
  目录合并用 robocopy /E，避免 Copy-Item 目录到已存在同名目录时套出 X\X 嵌套副本。

.PARAMETER Engine
  Bones 引擎检出目录（含 workspace.blood）。默认 C:\World\bones-games-engine。

.PARAMETER GameName
  引擎 games 下的游戏目录/包名。默认 theword_walk。

.PARAMETER Build
  同步后执行 blood check 与 blood build（release，输出 build\<GameName>.exe）。

.PARAMETER Verify
  构建后再做一次无窗冒烟，产出截图与 stderr 日志到引擎 build\。

.PARAMETER Frames
  Verify 时的无窗帧数。默认 120。

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File view\walk\sync-to-engine.ps1
  只同步资产与 Blood 源码。

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File view\walk\sync-to-engine.ps1 -Build
  同步并重新编译 exe。

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File view\walk\sync-to-engine.ps1 -Build -Verify -Frames 120
  同步、编译、无窗截图冒烟一条龙。
#>
[CmdletBinding()]
param(
  [string]$Engine = 'C:\World\bones-games-engine',
  [string]$GameName = 'theword_walk',
  [switch]$Build,
  [switch]$Verify,
  [int]$Frames = 120
)

$ErrorActionPreference = 'Stop'

$walkDir   = $PSScriptRoot
$repoRoot  = (Resolve-Path (Join-Path $walkDir '..\..')).Path
$srcWalk   = Join-Path $repoRoot 'view\walk'
$srcAssets = Join-Path $repoRoot 'view\assets'
$gameDir   = Join-Path $Engine "games\$GameName"
$dstAssets = Join-Path $gameDir 'assets'

if (-not (Test-Path (Join-Path $Engine 'workspace.blood'))) {
  throw "找不到 Bones 引擎：'$Engine'（缺少 workspace.blood）。用 -Engine 指定正确检出目录。"
}
if (-not (Test-Path $srcAssets)) { throw "找不到真源资产目录：$srcAssets" }

New-Item -ItemType Directory -Force -Path $dstAssets | Out-Null

Write-Host "==> [1/3] Blood 源码  $srcWalk\*.blood -> $gameDir" -ForegroundColor Cyan
Copy-Item (Join-Path $srcWalk '*.blood') $gameDir -Force

Write-Host "==> [2/3] 城市场景" -ForegroundColor Cyan
Copy-Item (Join-Path $srcAssets 'world_wasteland_city.scene') (Join-Path $dstAssets 'world_wasteland_city.scene') -Force

Write-Host "==> [2b/3] 资产根 decal 配方（*.mat）" -ForegroundColor Cyan
$mats = @(Get-ChildItem $srcAssets -Filter *.mat -File)
if ($mats.Count -gt 0) {
  foreach ($m in $mats) {
    Write-Host "    - $($m.Name)"
    Copy-Item $m.FullName $dstAssets -Force
  }
} else { Write-Host "    skip（不存在）: *.mat" }

Write-Host "==> [3/3] 资产目录（robocopy /E）" -ForegroundColor Cyan
# 'sounds' 是阶段 6.2 的 11 个 *.sfx 音频配方（步行用 teach_sfx 读 assets/sounds/*.sfx）。
$dirs = @('city', 'souls-cast', 'kenney\wasteland', 'wasteland', 'fonts', 'creatures', 'sounds')
foreach ($d in $dirs) {
  $src = Join-Path $srcAssets $d
  if (-not (Test-Path $src)) { Write-Host "    skip（不存在）: $d"; continue }
  $dst = Join-Path $dstAssets $d
  Write-Host "    - $d"
  robocopy $src $dst /E /R:1 /W:1 /NFL /NDL /NP | Out-Null
  if ($LASTEXITCODE -ge 8) { throw "robocopy 失败：$d（退出码 $LASTEXITCODE）" }
}
Write-Host "==> 同步完成：$gameDir" -ForegroundColor Green

if ($Build -or $Verify) {
  Push-Location $Engine
  try {
    Write-Host '==> blood check' -ForegroundColor Cyan
    blood check "${GameName}.main"
    if ($LASTEXITCODE -ne 0) { throw 'blood check 未通过' }

    Write-Host '==> blood build (release)' -ForegroundColor Cyan
    blood build "${GameName}.main" --release -o "build\$GameName.exe"
    if ($LASTEXITCODE -ne 0) { throw 'blood build 失败' }
    Write-Host "==> 构建完成：$(Join-Path $Engine "build\$GameName.exe")" -ForegroundColor Green
  }
  finally { Pop-Location }
}

if ($Verify) {
  $stamp = Get-Date -Format 'yyyyMMdd_HHmmss'
  $shot = Join-Path $Engine "build\${GameName}_sync_$stamp.png"
  $log  = Join-Path $Engine "build\${GameName}_sync_$stamp.log"
  $exe  = Join-Path $Engine "build\$GameName.exe"
  if (-not (Test-Path $exe)) { throw "找不到 exe：$exe（先加 -Build）" }

  $env:BONES_HEADLESS = '1'
  $env:BONES_FRAMES   = "$Frames"
  $env:BONES_SHOT     = $shot

  Write-Host "==> 无窗冒烟：$Frames 帧" -ForegroundColor Cyan
  $p = Start-Process $exe -WorkingDirectory $Engine -RedirectStandardError $log -PassThru -WindowStyle Hidden
  if (-not $p.WaitForExit(120000)) {
    try { $p.Kill() } catch {}
    Write-Warning '无窗运行超过 120s，已结束进程；请看日志。'
  }
  Write-Host "==> 截图：$shot" -ForegroundColor Green
  Write-Host "==> 日志：$log"  -ForegroundColor Green
}
