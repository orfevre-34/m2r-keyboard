#requires -Version 7
<#
.SYNOPSIS
  M2R の ZMK ファームウェア(左右)を Docker でビルドする。

.DESCRIPTION
  イメージ zmkfirmware/zmk-build-arm:stable を使い、west のワークスペースは Docker のボリューム
  (既定 m2r-zmk-config-ws)に置く。config/ は /ws/config に読み取り専用でマウントする。
  ボリュームが空なら west init と west update(ZMK・Zephyr などの取得、約 3GB)を行い、
  あれば west update で config/west.yml の revision に合わせる。

  出力(このスクリプトと同じフォルダの out/):
    west_update.log, build_left.log, build_right.log, m2r_left.uf2, m2r_right.uf2

.PARAMETER Clean
  ワークスペースのボリュームを削除して、取得からやり直す(再現性の確認用)。

.EXAMPLE
  pwsh -File firmware\zmk-config\build.ps1
#>
[CmdletBinding()]
param(
    [string]$Image = 'zmkfirmware/zmk-build-arm:stable',
    [string]$Volume = 'm2r-zmk-config-ws',
    [string]$Board = 'xiao_ble//zmk',
    [string[]]$Shields = @('m2r_left', 'm2r_right'),
    [switch]$Clean
)

$ErrorActionPreference = 'Stop'

$root = $PSScriptRoot
$configDir = Join-Path $root 'config'
$outDir = Join-Path $root 'out'
New-Item -ItemType Directory -Force $outDir | Out-Null

if ($Clean) {
    docker volume rm -f $Volume | Out-Null
}
docker volume create $Volume | Out-Null

# Windows のパスをそのまま -v に渡す(PowerShell から実行すること。Git Bash ではパスが変換される)
$mounts = @(
    '-v', "${configDir}:/ws/config:ro",
    '-v', "${outDir}:/out",
    '-v', "${Volume}:/ws"
)

function Invoke-InContainer {
    param([string]$Script, [string]$LogFile)
    # このファイルが CRLF で保存されても bash が構文エラーにならないよう、CR を取り除く
    $Script = $Script -replace "`r", ''
    $args2 = @('run', '--rm') + $mounts + @('-w', '/ws', $Image, 'bash', '-euo', 'pipefail', '-c', $Script)
    docker @args2 2>&1 | Tee-Object -FilePath $LogFile
    if ($LASTEXITCODE -ne 0) {
        throw "docker が終了コード $LASTEXITCODE で失敗しました(ログ: $LogFile)"
    }
}

# 1. ワークスペースの用意(初回は init、以後は update だけ)
$setup = @'
if [ ! -d /ws/.west ]; then west init -l /ws/config; fi
west update
west list zmk zmk-pmw3610-driver zmk-rgbled-widget zmk-mouse-gesture zephyr
for p in zmk zmk-pmw3610-driver zmk-rgbled-widget zmk-mouse-gesture zephyr; do
  printf '%s: ' "$p"; git -C "/ws/$p" log -1 --format='%H %cd %s'
done
printf 'Zephyr VERSION: '; grep -E '^(VERSION_MAJOR|VERSION_MINOR|PATCHLEVEL)' /ws/zephyr/VERSION | tr -d ' \n'; echo
'@
Invoke-InContainer -Script $setup -LogFile (Join-Path $outDir 'west_update.log')

# 2. 左右のビルド(-p always: 毎回ビルドディレクトリを作り直す)
foreach ($shield in $Shields) {
    $side = $shield -replace '^m2r_', ''
    $build = @"
west zephyr-export > /dev/null
west build -p always -s zmk/app -d /ws/build/$side -b '$Board' -- -DSHIELD=$shield -DZMK_CONFIG=/ws/config -DZMK_EXTRA_MODULES=/ws/config/m2r-layer-notify
cp /ws/build/$side/zephyr/zmk.uf2 /out/m2r_$side.uf2
"@
    Invoke-InContainer -Script $build -LogFile (Join-Path $outDir "build_$side.log")
}

Get-ChildItem (Join-Path $outDir '*.uf2') | Select-Object Name, Length, LastWriteTime | Format-Table -AutoSize
