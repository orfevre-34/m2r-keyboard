<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/m2r-wordmark-dark.svg">
    <img src="assets/logo/m2r-wordmark.svg" alt="M2R" width="320">
  </picture>
</p>

# M2R Keyboard

[moNa2](https://note.com/pooh_polo/n/ncfce62c909f5) に影響を受けた、43 キーの無線分割キーボードです。ファームウェア、設定アプリ、ケースのデータ、ビルドガイドを公開しています。

![M2R が組み上がる様子](docs/build-guide/images/00-hero.gif)

## 特徴

- **トラックボールとロータリーエンコーダ**:右手側に 25mm のボール、左手側にエンコーダ
- **2 つの無線接続**:Bluetooth と、専用ドングルを使う 2.4GHz 接続を切り替えられる
- **専用の設定アプリ**:キーの割り当てやカーソルの速さを、Windows と macOS の M2R Console で変更できる
- **折りたたみ式のテント脚**:ケースに内蔵。約 14° の角度を付けられる
- **持ち運びやすい形**:左右の底面どうしが磁石で付く

## ダウンロード

設定アプリ(Windows / macOS)とファームウェアは、[最新の Release](https://github.com/orfevre-34/m2r-keyboard/releases/latest) からダウンロードできます。

## ドキュメント

- [ビルドガイド](docs/build-guide/README.md):組み立ての手順
- [部品表](hardware/bom/README.md):必要な部品と購入リンク
- [ハードウェアのデータ](hardware/README.md):ケースの 3D データと基板の外形
- [M2R Console の使い方](docs/console.md):キーの割り当てやトラックボールの設定
- [ファームウェア](docs/firmware.md):書き込みと更新の方法
- [開発者向けの説明](docs/development.md):ビルドとリリースの方法

メイン基板の回路図と製造データは公開していません。このリポジトリのデータだけでは、メイン基板を製造できません。

## ライセンス

プログラムは MIT、ハードウェアのデータは CERN-OHL-P-2.0、文書と画像は CC BY 4.0 です。詳しくは [LICENSE.md](LICENSE.md) を参照してください。
