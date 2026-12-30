# nRF52840 MDK USB Dongle ケース

makerdiary nRF52840 MDK USB Dongle(Seeed 102080028)の、ケースなしの基板用です。ピンヘッダーをはんだ付けした基板は入りません。PCA10059 用は [`../dongle-case/`](../dongle-case) です。

![完成、分解、断面](preview.png)

`uv run hardware/dongle-case-mdk/dongle_case_mdk.py` で `out/` に STL・3MF・STEP を出力します。寸法はスクリプト冒頭の定数で変更できます。

| 部品 | ファイル | 印刷の向き |
|---|---|---|
| 本体 | `out/tray.stl` | 底が下 |
| ふた | `out/lid.stl` | ロゴ面が下 |
| ボタン(ロゴの丸) | `out/button.stl` | つばが下 |

`out/dongle-case-mdk.3mf` は全部品を配置済みです。PLA・単色・サポートなしで印刷できます。
`dongle-case-mdk-A1-0.2mm-PLA.3mf` は Bambu Studio の設定入りプロジェクトです(A1、0.2 mm ノズル、積層 0.14 mm、PLA Matte)。形状を変えたときは作り直してください。

## 組み立て

1. 基板を、部品面を上にして本体に入れる
2. ボタンをふたの裏から穴に差し込む
3. ふたを閉めて、爪がはまるまで押す

- ロゴの丸を押すと、基板のボタン(USER/RESET)が押されます。書き込みモードにするときは、押したまま USB ポートに挿します。
- ボタンの横の穴から RGB LED が見えます。電源表示の緑の LED はふたで隠れます。
- 開けるときは、端面の上側の切り欠きに薄い工具を入れてこじ開けます。

## 寸法の根拠

基板の外形、板厚、部品の座標は、makerdiary が公開している [3D モデルと寸法図](https://github.com/makerdiary/nrf52840-mdk-usb-dongle/blob/main/docs/hardware.md)によります。実物の基板での確認はまだです。すき間と爪の寸法は PCA10059 用と同じです。ボタンが押されたままになるとき、または押しても反応しないときは `SW_H` を調整します。
