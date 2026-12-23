# 部品表(1 台分)

<!-- bom.csv から自動生成。直すのは bom.csv -->

作り方は[ビルドガイド](../../docs/build-guide/README.md)にあります。メイン基板と 3D プリント部品は含みません。
価格と在庫は確認日のものです。注文の前に、商品ページで仕様を確かめてください。

## 電子部品

| 部品 | 必要数 | 購入先 | 価格(税込) | メモ |
|---|---:|---|---|---|
| マイコン<br>`Seeed XIAO nRF52840 Plus` | 2 | [遊舎工房](https://shop.yushakobo.jp/products/10946)<br>代替:[マルツ](https://www.marutsu.co.jp/pc/i/3765941/) | 2,200 円 / 個 | **Plus** の付かない版は使えない |
| キースイッチ(Choc V2)<br>`Kailh Deep Sea Silent mini Islet` | 42 | [遊舎工房](https://shop.yushakobo.jp/products/11937) | 3,150 円 / 35 個、135 円 / 個 | 35 個入り 1 つと単品 7 個。基板は Choc V1 にも対応するが、`keycap` は Choc V2 用 |
| スイッチソケット<br>`Kailh CPG135001S30` | 42 | [遊舎工房](https://shop.yushakobo.jp/products/a01ps) | 187 円 / 10 個 | 「Kailh Choc ロープロファイル用」を選ぶ。5 袋 |
| ダイオード<br>`1N4148W(SOD-123)` | 43 | [秋月電子](https://akizukidenshi.com/catalog/g/g116985/)<br>代替:[遊舎工房](https://shop.yushakobo.jp/products/a0800di-02-100) | 160 円 / 40 個 | 2 袋。遊舎工房は 100 個入り 220 円(SOD-123 の記載なし) |
| ローラーエンコーダ<br>`CKW12` | 1 | [遊舎工房](https://shop.yushakobo.jp/products/ckw12) | 1,430 円 / 個 | 組み立てた高さを測り、合うトッププレートを印刷する |
| 電源スイッチ<br>`C&K PCM12SMTR` | 2 | [マルツ](https://www.marutsu.co.jp/pc/i/2577073/)<br>代替:[マルツ(取り寄せ)](https://www.marutsu.co.jp/pc/i/1825852/) | 338 円 / 個 |  |
| 電池コネクタ<br>`JST S2B-PH-SM4-TB` | 2 | [秋月電子](https://akizukidenshi.com/catalog/g/g112810/) | 40 円 / 個 |  |
| センサーコネクタ<br>`JST SM06B-SRSS-TB` | 1 | [マルツ](https://www.marutsu.co.jp/pc/i/46086997/) | 179 円 / 個 |  |
| センサーケーブル<br>`JST A06SR06SR30K51B` | 1 | [DigiKey](https://www.digikey.jp/en/products/detail/jst-sales-america-inc/A06SR06SR30K51B/6009387) | 239 円 / 本 | 片方のコネクタを切って使う。税込かは未確認 |
| 電池(3.7V 300mAh)<br>`DTP502035(PHR)` | 2 | [マルツ](https://www.marutsu.co.jp/pc/i/1559500/) | 1,087 円 / 個 | つなぐ前に極性をテスターで測る |

## トラックボール

| 部品 | 必要数 | 購入先 | 価格(税込) | メモ |
|---|---:|---|---|---|
| センサー基板<br>`PMW3610 ブレイクアウト基板(センサー・レンズ付き)` | 1 | [BOOTH(zzz-kbd)](https://booth.pm/en/items/7066618) | 3,500 円 / 組 | センサーのはんだ付けは自分で行う |
| ボール 25mm<br>`Keychron 25mm トラックボール` | 1 | [遊舎工房](https://shop.yushakobo.jp/products/18361) | 1,540 円 / 個 | 作者は赤い球に替えて動きが改善した。この商品に赤はなく、色ごとの動作は未確認 |
| 支持球 2mm<br>`ジルコニア(ZrO2)2.0mm` | 3 | [Amazon](https://www.amazon.co.jp/dp/B0824LH64S) | 762 円 / 10 個 |  |

## ネジ・機構部品

| 部品 | 必要数 | 購入先 | 価格(税込) | メモ |
|---|---:|---|---|---|
| M2 インサート<br>`外径 3.5 × 長さ 3mm` | 13 | [Amazon](https://www.amazon.co.jp/dp/B0DB1FB1BW) | 915 円 / 100 個 | 左ケース 5、右ケース 4、ボール受け 4 |
| M2×5 なべ小ねじ<br>`JIS B 1111(頭 3.5 × 1.3mm)` | 8 | [Amazon](https://www.amazon.co.jp/dp/B00MIA9VLO) | 550 円 / 100 本 | 頭が 3.6 × 1.3mm を超えるとプレートから出る |
| M2×8 なべ小ねじ<br>`JIS B 1111(頭 3.5 × 1.3mm)` | 1 | [Amazon](https://www.amazon.co.jp/dp/B00MIAHRHY) | 550 円 / 100 本 | 右の H1 用 |
| M2×16 皿小ねじ<br>`ステンレス` | 4 | [モノタロウ](https://www.monotaro.com/p/0550/8185/) | 989 円 / 110 本 | 頭の径は 4.4mm 以下 |
| 平行ピン<br>`3 × 10mm ステンレス` | 4 | [Amazon](https://www.amazon.co.jp/dp/B01N5KMJOW)<br>代替:[Amazon](https://www.amazon.co.jp/dp/B07YWH5P8B) | 772 円 / 10 本 | テント脚の軸 |
| ゴム足<br>`直径 5 × 2mm シリコン` | 4 | [Amazon](https://www.amazon.co.jp/dp/B0BQZ78CWM) | 648 円 / 100 個 | テント脚の先 |
| ネオジム磁石<br>`直径 6 × 2mm` | 8 | [Amazon](https://www.amazon.co.jp/dp/B0DWMSM5H5) | 750 円 / 10 個 | 左右を重ねて持ち運ぶため |
| ポリイミドテープ<br>`幅 20mm` | 1 | [Amazon](https://www.amazon.co.jp/dp/B099MQ5HBG) | 899 円 / 巻 | 絶縁用 |

## なくてもよいもの

| 部品 | 必要数 | 購入先 | 価格(税込) | メモ |
|---|---:|---|---|---|
| キーキャップ(印刷しない場合)<br>`Tai-Hao MT165` | 42 | [遊舎工房](https://shop.yushakobo.jp/products/12577) | 70 円 / 個 | 16.5mm 角。`keycap` を印刷するなら不要 |
| 2.4GHz ドングル<br>`Nordic nRF52840 Dongle(PCA10059)` | 1 | [DigiKey](https://www.digikey.jp/en/products/detail/nordic-semiconductor-asa/NRF52840-DONGLE/9491124)<br>代替:[Amazon](https://www.amazon.co.jp/dp/B0F2J95GDR) | 3,269 円 / 個 | 確認日は DigiKey が在庫切れ |

リンクの確認日:2026-12-23
