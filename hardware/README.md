# M2R ハードウェア

![完成図](../docs/build-guide/images/01-finished.jpg)

作り方は[ビルドガイド](../docs/build-guide/README.md)、必要な部品は[部品表](bom/README.md)にあります。

| フォルダ | 内容 |
|---|---|
| [`pcb-outline/`](pcb-outline) | メイン基板の外形・取り付け穴・キー位置(DXF / SVG) |
| [`case/`](case) | 3D プリントする部品(STL / STEP)と印刷条件 |
| [`bom/`](bom) | 部品表(正本は `bom.csv`) |
| [`dongle-case/`](dongle-case) | 2.4GHz ドングル(PCA10059)のケース |
| [`dongle-case-mdk/`](dongle-case-mdk) | 2.4GHz ドングル(nRF52840 MDK USB Dongle)のケース |

## 公開していないもの

メイン基板の回路図、配線、ガーバーは公開していません。**このリポジトリのデータだけでは、メイン基板を製造できません。** 外形データは、ケースの改造や、自分で回路を設計する人のためのものです。

## moNa2 について

M2R は、白湯さんと shakupan さんの無線分割キーボード [moNa2](https://note.com/pooh_polo/n/ncfce62c909f5) に影響を受けた非公式の個人制作です。キー配置は moNa2 の公開写真から測った値を参考にしています。基板とケースのデータは新規に作ったもので、moNa2 の設計データは含みません。moNa2 の作者は、この制作物に関与していません。

ライセンスは [LICENSE.md](../LICENSE.md) を参照してください。
