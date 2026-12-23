<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/m2r-wordmark-dark.svg">
    <img src="assets/logo/m2r-wordmark.svg" alt="M2R" width="320">
  </picture>
</p>

# M2R Keyboard

[moNa2](hardware/README.md#mona2-について) に影響を受けた、43 キーの無線分割キーボードです。ファームウェア、設定アプリ、ケースのデータ、ビルドガイドを公開しています。

![M2R が組み上がる様子](docs/build-guide/images/00-hero.gif)

## 特徴

- **トラックボールとロータリーエンコーダ**:右手側に 25mm のボール、左手側にエンコーダ
- **2 つの無線接続**:Bluetooth と、専用ドングルを使う 2.4GHz 接続を切り替えられる
- **専用の設定アプリ**:キーの割り当てやカーソルの速さを、Windows と macOS の M2R Console で変更できる
- **折りたたみ式のテント脚**:ケースに内蔵。約 14° の角度を付けられる
- **持ち運びやすい形**:左右の底面どうしが磁石で付く

## 始め方

| やりたいこと | 見るところ |
|---|---|
| キーボードを組み立てる | [ビルドガイド](docs/build-guide/README.md)、[部品表](hardware/bom/README.md)(購入リンク付き) |
| 設定アプリやファームウェアをダウンロードする | [最新の Release](https://github.com/orfevre-34/m2r-keyboard/releases/latest) |
| 設定を変える | [M2R Console の使い方](docs/console.md) |
| ファームウェアを更新する | [ファームウェア](docs/firmware.md) |
| ケースを印刷・改造する | [ハードウェアのデータ](hardware/README.md) |
| 自分でビルドする | [開発者向けの説明](docs/development.md) |

メイン基板の回路図と製造データは公開していません。このリポジトリのデータだけでは、メイン基板を製造できません。

## ライセンス

プログラムは MIT、ハードウェアのデータは CERN-OHL-P-2.0、文書と画像は CC BY 4.0 です。詳しくは [LICENSE.md](LICENSE.md) を参照してください。
