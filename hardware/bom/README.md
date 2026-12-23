# 部品表(1 台分)

<!-- bom.csv から自動生成。編集は bom.csv で行う -->

作り方は[ビルドガイド](../../docs/build-guide/README.md)にあります。メイン基板と 3D プリント部品は含みません。

> **「最低数」は 1 台にちょうど必要な数です。予備を買うことを強くおすすめします。** センサーケーブルは特にちぎれやすく、小さな表面実装部品もなくしたり熱で傷めたりします。「目安」は予備込みの数か、1 袋の入り数です。

価格は税込です。価格と在庫は確認日のものなので、注文の前に商品ページで仕様を確かめてください。

## 電子部品

| 部品 | 最低数 | 目安 | 購入先 | 価格(税込) | メモ |
|---|---:|---:|---|---|---|
| マイコン<br>`Seeed XIAO nRF52840 Plus` | 2 | 3 | [遊舎工房](https://shop.yushakobo.jp/products/10946)<br>代替:[マルツ](https://www.marutsu.co.jp/pc/i/3765941/) | 2,200 円 / 個 | **Plus** の付かないモデルは使えない |
| キースイッチ<br>`Kailh Choc V1 / V2` | 42 | 45 | お好みのもの |  | ソケットに合う Choc 用。印刷する `keycap` を使うなら Choc V2(十字の軸) |
| スイッチソケット<br>`Kailh CPG135001S30` | 42 | 50 | [遊舎工房](https://shop.yushakobo.jp/products/a01ps) | 187 円 / 10 個 | 「Kailh Choc ロープロファイル用」を選ぶ。10 個入り 5 袋 |
| ダイオード<br>`1N4148W(SOD-123)` | 43 | 80 | [秋月電子](https://akizukidenshi.com/catalog/g/g116985/) | 160 円 / 40 個 | 40 個入り 2 袋 |
| ロータリーエンコーダ<br>`CKW12` | 1 | 1 | [遊舎工房](https://shop.yushakobo.jp/products/ckw12) | 1,430 円 / 個 | 左だけ。組み立ては[販売元のガイド](https://github.com/yushakobo/build-documents/blob/master/Accessory_parts/CKW12/readme.md)を参照する |
| 電源スイッチ<br>`C&K PCM12SMTR` | 2 | 4 | [マルツ](https://www.marutsu.co.jp/pc/i/2577073/)<br>代替:[マルツ(取り寄せ)](https://www.marutsu.co.jp/pc/i/1825852/) | 338 円 / 個 | 小さく、レバーを折りやすい |
| 電池コネクタ<br>`JST S2B-PH-SM4-TB` | 2 | 4 | [秋月電子](https://akizukidenshi.com/catalog/g/g112810/) | 40 円 / 個 |  |
| センサーコネクタ<br>`JST SM06B-SRSS-TB` | 1 | 2 | [マルツ](https://www.marutsu.co.jp/pc/i/46086997/) | 179 円 / 個 |  |
| センサーケーブル<br>`JST A06SR06SR30K51B` | 1 | 3 | [マルツ](https://www.marutsu.co.jp/GoodsListNavi.jsp?q=A06SR06SR30K51B) | 375.57 円 / 本 | **線が細くちぎれやすいので、必ず予備を買う**。片方のコネクタを切って使う。線は 6 本とも黒 |
| 電池(3.7V 300mAh)<br>`DTP502035(PHR)` | 2 | 2 | [マルツ](https://www.marutsu.co.jp/pc/i/1559500/) | 1,087 円 / 個 | つなぐ前に極性をテスターで測る |

## トラックボール

| 部品 | 最低数 | 目安 | 購入先 | 価格(税込) | メモ |
|---|---:|---:|---|---|---|
| センサー基板<br>`PMW3610 ブレイクアウト基板(センサー・レンズ付き)` | 1 | 1 | [BOOTH(zzz-kbd)](https://booth.pm/ja/items/7066618) | 3,500 円 / 組 | センサーのはんだ付けは自分で行う |
| ボール 25mm<br>`Keychron 25mm トラックボール` | 1 | 1 | [遊舎工房](https://shop.yushakobo.jp/products/18361) | 1,540 円 / 個 | **ブラックは選ばない**(センサーが読み取りにくい)。作者の環境では、グレーのボールで安定して動いている。この商品で近い色はシルバー |
| 支持球 2mm<br>`ジルコニア(ZrO2)2.0mm` | 3 | 10 | [Amazon](https://www.amazon.co.jp/dp/B0824LH64S) | 762 円 / 10 個 | 10 個入り。小さくてなくしやすい |

## ネジ・機構部品

| 部品 | 最低数 | 目安 | 購入先 | 価格(税込) | メモ |
|---|---:|---:|---|---|---|
| M2 インサート<br>`外径 3.5 × 長さ 3mm` | 13 | 100 | [Amazon](https://www.amazon.co.jp/dp/B0DB1FB1BW) | 915 円 / 100 個 | 左ケース 5、右ケース 4、ボール受け 4 |
| M2×6 なべ小ねじ<br>`大阪魂 ステンレス(頭 3.5mm)` | 9 | 160 | [モノタロウ](https://www.monotaro.com/p/0550/6925/) | 1,099 円 / 160 本 | トッププレート用。左 5、右 4。頭は 3.6 × 1.3mm 以下 |
| M2×12 皿小ねじ<br>`大阪魂 ステンレス(頭 4.0mm)` | 4 | 125 | [モノタロウ](https://www.monotaro.com/p/0550/8151/) | 989 円 / 125 本 | ボール受け用。**8mm はインサートに届かない**。16mm は、先端と穴の奥の間が約 0.1mm しか残らないので使わない |
| 平行ピン<br>`3 × 10mm ステンレス` | 4 | 10 | [Amazon](https://www.amazon.co.jp/dp/B01N5KMJOW)<br>代替:[Amazon](https://www.amazon.co.jp/dp/B07YWH5P8B) | 772 円 / 10 本 | テント脚の軸 |
| ゴム足<br>`直径 5 × 2mm シリコン` | 4 | 100 | [Amazon](https://www.amazon.co.jp/dp/B0BQZ78CWM) | 648 円 / 100 個 | テント脚の先 |
| ネオジム磁石<br>`直径 6 × 2mm` | 8 | 10 | [Amazon](https://www.amazon.co.jp/dp/B0DWMSM5H5) | 750 円 / 10 個 | 左右を重ねて持ち運ぶため |
| カプトンテープ(ポリイミド)<br>`幅 20mm` | 1 | 1 | [Amazon](https://www.amazon.co.jp/dp/B099MQ5HBG) | 899 円 / 巻 | XIAO の仮止めと絶縁に使う |
| 細いリード線<br>`単線 0.5〜0.6mm(抵抗の足など)` | 4 | 10 | 手持ちのもの |  | XIAO の電池端子を確実につなぐため。長さ 15mm ほど |

## なくてもよいもの

| 部品 | 最低数 | 目安 | 購入先 | 価格(税込) | メモ |
|---|---:|---:|---|---|---|
| キーキャップ<br>`17mm ピッチに入るもの(16.5mm 角以下)` | 42 | 42 | お好みのもの |  | スイッチの軸に合うもの。`keycap` を印刷するなら不要 |
| 2.4GHz ドングル<br>`Nordic nRF52840 Dongle(PCA10059)` | 1 | 1 | [マルツ](https://www.marutsu.co.jp/GoodsListNavi.jsp?q=PCA10059)<br>代替:[DigiKey](https://www.digikey.jp/en/products/detail/nordic-semiconductor-asa/NRF52840-DONGLE/9491124) | 3,846 円 / 個 | Bluetooth だけで使うなら不要。確認日はマルツ・DigiKey とも在庫切れ(納期 16 週)。[Seeed の nRF52840 MDK USB Dongle](https://www.marutsu.co.jp/GoodsListNavi.jsp?q=102080028) は購入できるが、別の基板で、**今のファームウェアとケースは対応していない** |
| MagSafe リングシール<br>`UGREEN メタルリング(MagSafe 対応)` | 2 | 2 | [Amazon](https://www.amazon.co.jp/dp/B0CC8D8GKQ) | 1,259 円 / 2 枚 | ケース裏の溝に貼ると、MagSafe スタンドに付けられる。左右に 1 枚ずつ。2 枚入り 1 袋。ほかの製品なら外径 57.4mm 以下のもの |
| 滑り止めシール<br>`GRIPLUS スティック はがきサイズ` | 1 | 1 | [Amazon](https://www.amazon.co.jp/dp/B08C9Z2K4C) | 1,320 円 / 1 枚 | **おすすめ。** ケース裏の机に当たる所に貼ると、入力中にケースがずれにくい。カット済みなので、はがして貼るだけ |

リンクの確認日:2026-12-23
