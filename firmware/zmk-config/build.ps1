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

.PARAMETER Rf
  2.4GHz(USB ドングル)と BLE を切り替えられる版をビルドする。既定の左右はビルドしない。
  出力: m2r_rf_left.uf2, m2r_rf_right.uf2, m2r_dongle.hex, m2r_dongle.zip(PCA10059 の Nordic DFU 用)、
  m2r_dongle_mdk.uf2(makerdiary nRF52840 MDK USB Dongle 用)。
  zip の作成には uv が要る。書き込みの手順は RF.md を参照。

.PARAMETER Console
  M2R Console が使う。左右を 2.4GHz 対応でビルドし、ドングルはビルドしない。
  出力名は m2r_left.uf2 / m2r_right.uf2(settings_reset は settings_reset.uf2)。

.PARAMETER ConfigRoot
  config/ と out/ のあるフォルダ。既定はこのスクリプトのフォルダ。

.PARAMETER RfModule
  2.4GHz 用モジュールのフォルダ。既定は ConfigRoot の m2r-rf。

.PARAMETER Clean
  ワークスペースのボリュームを削除して、取得からやり直す(再現性の確認用)。

.EXAMPLE
  pwsh -File firmware\zmk-config\build.ps1

.EXAMPLE
  pwsh -File firmware\zmk-config\build.ps1 -Rf
#>
[CmdletBinding()]
param(
    [string]$Image = 'zmkfirmware/zmk-build-arm:stable',
    [string]$Volume = 'm2r-zmk-config-ws',
    [string]$Board = 'xiao_ble//zmk',
    [string[]]$Shields = @('m2r_left', 'm2r_right'),
    [switch]$Clean,
    [switch]$Rf,
    [switch]$Console,
    [string]$ConfigRoot = $PSScriptRoot,
    [string]$RfModule = (Join-Path $ConfigRoot 'm2r-rf')
)

$ErrorActionPreference = 'Stop'

$root = $ConfigRoot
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

if ($Rf -or $Console) {
    # config/ の外に置く。config/ の中身はすべて M2R Console に同梱されるため
    $mounts += '-v', "${RfModule}:/ws/m2r-rf:ro"
}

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
$prefix = $Rf ? 'rf_' : ''
foreach ($shield in $Shields) {
    $modules = '/ws/config/m2r-layer-notify'
    $extra = ''
    # settings_reset には BT レイヤーがないので、2.4GHz の設定は加えない
    if (($Rf -or $Console) -and $shield -ne 'settings_reset') {
        $modules += ';/ws/m2r-rf'
        $extra = ' -DEXTRA_DTC_OVERLAY_FILE=/ws/m2r-rf/m2r_rf.overlay'
    }
    $side = $prefix + ($shield -replace '^m2r_', '')
    $outName = $shield -eq 'settings_reset' ? 'settings_reset.uf2' : "m2r_$side.uf2"
    $build = @"
west zephyr-export > /dev/null
west build -p always -s zmk/app -d /ws/build/$side -b '$Board' -- -DSHIELD=$shield -DZMK_CONFIG=/ws/config '-DZMK_EXTRA_MODULES=$modules'$extra
cp /ws/build/$side/zephyr/zmk.uf2 /out/$outName
"@
    Invoke-InContainer -Script $build -LogFile (Join-Path $outDir "build_$side.log")
}

# 3. ドングル(PCA10059 と MDK USB Dongle。どちらも書き込み済みのブートローダーを残す)
if ($Rf) {
    $build = @'
west zephyr-export > /dev/null
west build -p always -s /ws/m2r-rf/dongle -d /ws/build/dongle -b nrf52840dongle/nrf52840
cp /ws/build/dongle/zephyr/zephyr.hex /out/m2r_dongle.hex
west build -p always -s /ws/m2r-rf/dongle -d /ws/build/dongle_mdk -b nrf52840_mdk_usb_dongle/nrf52840
cp /ws/build/dongle_mdk/zephyr/zephyr.uf2 /out/m2r_dongle_mdk.uf2
'@
    Invoke-InContainer -Script $build -LogFile (Join-Path $outDir 'build_dongle.log')

    # Nordic の Open DFU(SDK 15 以降の形式)には nrfutil 6 系の pkg を使う。adafruit-nrfutil の zip は
    # 旧形式(初期化パケットが protobuf ではない)なので使わない
    $zip = Join-Path $outDir 'm2r_dongle.zip'
    uv run --no-project --python 3.10 --with nrfutil==6.1.7 nrfutil pkg generate --hw-version 52 --sd-req 0x00 `
        --application-version 1 --application (Join-Path $outDir 'm2r_dongle.hex') $zip
    if ($LASTEXITCODE -ne 0) { throw 'DFU 用 zip を作れませんでした' }
}

Get-ChildItem $outDir -Include '*.uf2', '*.hex', '*.zip' -Recurse | Select-Object Name, Length, LastWriteTime | Format-Table -AutoSize
