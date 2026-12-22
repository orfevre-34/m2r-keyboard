# nRF52840 Dongle (PCA10059) ケース

`uv run hardware/dongle-case/dongle_case.py` で `out/` に STL・3MF・STEP を出力します。寸法はスクリプト冒頭の定数で変更できます。

| 部品 | ファイル | 印刷の向き |
|---|---|---|
| 本体 | `out/tray.stl` | 底が下 |
| ふた | `out/lid.stl` | ロゴ面が下 |
| ボタン(ロゴの丸) | `out/button.stl` | つばが下 |

`out/dongle-case.3mf` は全部品を配置済みです。PLA・単色・サポートなしで印刷できます。
`dongle-case-A1-0.2mm-PLA.3mf` は Bambu Studio の設定入りプロジェクトです(A1、0.2 mm ノズル、積層 0.14 mm、PLA Matte)。`lid-only-A1-0.2mm-PLA.3mf` はふただけを印刷するものです。形状を変えたときは作り直してください。

## 組み立て

1. 基板を本体に入れる
2. ボタンをふたの裏から穴に差し込む
3. ふたを閉めて、爪がはまるまで押す

- ロゴの丸を押すと SW1 が押されます。
- アンテナ側の端面の穴に直径 1 mm 程度のピンを挿すと RESET が押されます。
- 開けるときは、端面の上側の切り欠きに薄い工具を入れてこじ開けます。

## 寸法の根拠

基板の外形と部品の座標は Nordic の PCA10059 Hardware files 2.1.1、スイッチは C&K PTS810 / PTS840 のデータシートによります。板厚 `PCB_T` は実測の約 1.9 mm です(同ファイルの層構成では約 2.0 mm)。
