# ライセンス

| 対象 | ライセンス |
|---|---|
| `app/`、`firmware/`、`tools/`、`hardware/**/*.py` | [MIT](LICENSES/MIT.txt) |
| `hardware/` の形状データ(DXF、SVG、STEP、STL、3MF)と部品表 | [CERN-OHL-P-2.0](LICENSES/CERN-OHL-P-2.0.txt) |
| `docs/` の文章と画像 | [CC BY 4.0](LICENSES/CC-BY-4.0.txt) |

- メイン基板の回路図・配線・製造データは、このリポジトリに含まれず、上のライセンスの対象でもありません。
- `tools/build-guide/sensor_board.json` は [siderakb/pmw3610-pcb](https://github.com/siderakb/pmw3610-pcb) から書き出したデータで、CERN-OHL-P-2.0 に従います。ビルドガイドのセンサー基板の図は、このデータをもとに描いています。
- ビルドガイドの XIAO の図は、Seeed Studio が公開している基板データ・3D モデル・写真から寸法を測って描いたものです。Seeed Studio のロゴと製品名は同社のもので、上のライセンスの対象ではありません。
- ZMK などの外部モジュールは、それぞれのライセンスに従います。
- `assets/logo/` のロゴと M2R の名称は、改変品が公式品だと誤解される使い方をしないでください。

M2R Console に同梱しているフォント Ricty Diminished は、SIL Open Font License 1.1 です。著作権表示と全文は [OFL.txt](app/src/assets/fonts/OFL.txt) にあります。
