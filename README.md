<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/m2r-wordmark-dark.svg">
    <img src="assets/logo/m2r-wordmark.svg" alt="M2R" width="320">
  </picture>
</p>

# M2R Keyboard — ZMK ファームウェアと M2R Console

moNa2 に影響を受けた 43 キーの無線分割キーボード **M2R** のリポジトリです。ZMK ファームウェア、Windows / macOS 用の設定アプリ **M2R Console**、ケースなどのハードウェアデータを収めています。

構成は Seeed XIAO nRF52840 Plus、右手側の PMW3610 と 25mm トラックボール、左手側のロータリーエンコーダです。

![M2R](docs/build-guide/images/01-finished.jpg)

## リポジトリの構成

```text
m2r-keyboard/
├── firmware/
│   └── zmk-config/          # ZMK shield、キーマップ、BLE レイヤー通知モジュール、Docker ビルドスクリプト
├── hardware/                # 基板外形、3D プリント用ケース、部品表、ドングルケース
├── docs/build-guide/        # 図入りのビルドガイド
├── app/                     # M2R Console(Tauri v2 + React + TypeScript + Rust / WinRT・CoreBluetooth)
└── .github/workflows/       # ファームウェアとアプリの自動ビルド・リリース
```

## ハードウェア

- [ビルドガイド](docs/build-guide/README.md)
- [部品表](hardware/bom/README.md)(購入リンク付き)
- [ケースと基板外形のデータ](hardware/README.md)

回路図、配線、ガーバーは公開していません。このリポジトリのデータだけでは、メイン基板を製造できません。ライセンスは [LICENSE.md](LICENSE.md) にあります。

## ファームウェア(`firmware/zmk-config`)

- **ボード**:`xiao_ble//zmk`(Seeed XIAO nRF52840 / Plus)
- **shield**:`m2r_left`(ペリフェラル、ロータリーエンコーダ)、`m2r_right`(セントラル、PMW3610 トラックボール)
- **機能**:
  - 左右分割の BLE 接続。左の電池残量は右が取得して中継する(`CONFIG_ZMK_SPLIT_BLE_CENTRAL_BATTERY_LEVEL_PROXY`)
  - BLE GATT 経由の ZMK Studio(`CONFIG_ZMK_STUDIO`)
  - PMW3610 トラックボール。オートマウスレイヤー、スクロールレイヤー、4 方向ジェスチャーに対応(`zmk-pmw3610-driver`、`zmk-mouse-gesture`)
  - 本体の RGB LED による状態表示(`zmk-rgbled-widget`)
  - 独自の Zephyr モジュール `m2r-layer-notify`。有効なレイヤーの通知、出力先と BT プロファイルの操作、Alt を押し続けるウィンドウ切り替え、ロータリーエンコーダのライブ設定を BLE GATT で提供する

### ローカルでのビルド(Docker + PowerShell 7)

```powershell
pwsh -File firmware\zmk-config\build.ps1
```

`.uf2` は `firmware/zmk-config/out/` にできます。

- `m2r_left.uf2`
- `m2r_right.uf2`

west の Docker ボリュームを最初から作り直すときは `-Clean` を付けます。

```powershell
pwsh -File firmware\zmk-config\build.ps1 -Clean
```

## USB でのライブ設定とアプリからの DFU(v0.11.0)

先に、UF2 の書き込みが許可されている PC で、対応するファームウェアを左右それぞれに入れてください。会社などが管理する PC で使う前に、XIAO のブートローダーと USB ディスクリプタを、その許可された PC で確認します。リセットの 2 回押し、不正なイメージ、転送の中断があると、ストレージデバイスとして認識されることがあります。USB と Bluetooth の利用は、所属組織の規定に従ってください。

**ライブ設定**では、右だけをデータ通信対応の USB ケーブルでつなぎ、**USB 接続へ** を選びます。Studio を使うときは、バッテリー画面でキーボードの出力先を USB にします。Console は ZMK のシリアルポートが 2 つ(M2R 設定用と Studio 用)あることを前提にしています。エンコーダ、トラックボール、マクロ、接続先の設定は前者を使います。有効なレイヤーの通知には、USB 接続中も BLE が必要です。電池残量は BLE か 2.4GHz ドングルから取得します。**BLE 接続へ** を選ぶと Bluetooth に戻ります。

**アプリからの更新**には [uv](https://docs.astral.sh/uv/) が必要です。初回は、バージョンを固定した adafruit-nrfutil と Bleak を uv が取得します。更新する側をビルドするか、Release の UF2 を、設定したワークスペースの **out** フォルダに置きます。更新する側だけを DFU モードにしてください。電源投入か 1 回のリセットから 6 秒以内に、次の最上段の物理キーを 3 秒間押し続けます。

| モード | 左 | 右 | 更新先 |
| --- | --- | --- | --- |
| USB シリアル DFU | Q W T | Y U P | XIAO のシリアルポート(2886:0044、0045、0064) |
| Bluetooth OTA | Q R T | Y O P | AdaDFU(モデル名 XIAO nRF52840)、電池で動作中 |

**ビルド & 書込** でモードを選び、**更新先を検索** を押します。更新先を確かめ、左右の合う方を選んでください。ブートローダーは左右の区別を返しません。更新中は電源を切らないでください。旧方式の BLE DFU は、信頼できる場所で使ってください。どちらのモードも対応する [Adafruit ブートローダー](https://github.com/adafruit/Adafruit_nRF52_Bootloader)が必要で、OTA には対応する SoftDevice も必要です。先に、許可された PC で試してください。XIAO のバージョンごとの動作は、実機で確認していません。

## 設定アプリ(`app` — M2R Console)

Tauri v2、React 19、Rust で作った Windows / macOS 用のアプリです。Windows では WinRT の BLE と Win32、macOS では CoreBluetooth とメニューバーを使います。

- **キーマップとマクロの編集**:43 キーを画面上で編集できます。`firmware/zmk-config` と、BLE 経由の **ZMK Studio** の両方に対応します
- **トラックボール、ロータリーエンコーダ、LED の設定**:PMW3610 の CPI、オートマウス、スクロール倍率、4 方向ジェスチャー、レイヤーごとのエンコーダの動作、RGB LED のしきい値を編集できます。エンコーダの動作には Alt を押し続けるウィンドウ切り替えも選べ、BLE でその場で変更して本体(NVS)に保存できます
- **接続モード**(v0.13.0 以降):サイドバーに、2.4GHz ドングル・Bluetooth・USB のどれでつながっているかと、左右の電池残量を常に表示します。ドングルとの切り替えは数秒で反映されます。`firmware/zmk-config/m2r-rf` から作ったドングルと右手側のファームウェアが必要です([RF.md](firmware/zmk-config/RF.md))。macOS でのドングルの読み取りは試していません
- **電池残量の表示**:左右の残量を、Windows のタスクバーのウィジェットか macOS のメニューバーにいつでも表示できます
- **macOS の HUD ショートカット**(v0.11.2 以降):「システム設定 → プライバシーとセキュリティ → 入力監視」で M2R Console を許可し、アプリを終了して開き直します。ベースレイヤーで左のエンコーダを押すと、HUD の表示が切り替わります。ショートカットは、どのキーボードの F24 にも反応します。メニューバーからの HUD 操作には、この許可は不要です
- **本体に保存するマクロと Bluetooth の接続先名**(v0.10.0 以降):更新した右手側のファームウェアを 1 回書き込み、Bluetooth でつなぎます。既存の設定がある PC で、マクロ画面とバッテリー画面に出る取り込み内容を確かめ、**マクロ・接続先名を本体に保存** を選びます。以前の固定マクロは、Studio で新しいスロットに割り当て直してください。その後の編集に再ビルドは不要です
  - ほかの PC は、接続時に本体の内容を読み込みます。別の PC で変更したときは、編集の前に読み込み直してください
  - 容量は 512 バイトです。UTF-8 の接続先名 5 個と、名前付きの `&kp` の並びを 8 個まで保存できます(1 つにつき 100 ステップまで。1 ステップ 4 バイトと管理情報を使います)
  - 削除したスロットを再利用すると、そのスロットへの既存のキー割り当ても引き継がれます
  - ペアリング済みの機器は内容を読み取れます。パスワードなどの秘密の情報は保存しないでください
- **キーマップ HUD**:現在のレイヤーを、常に手前に出る透明な画面に表示します。`m2r-layer-notify` の BLE サービスを使います
- **ファームウェアのビルドと書き込み**:Docker で左右をビルドし、USB シリアル DFU、Bluetooth OTA、UF2 のどれかで書き込みます

### 本体のレイヤー編集(v0.6.0)

対応する右手側のファームウェアを使い、ライブ接続と同じ出力先(USB か BLE)を選んでください。Console は接続時に Studio のキーマップを読み込みます。標準のビルドには、有効なレイヤーが 9 個、空きスロットが 7 個あります。スロットの保存領域は、ほかの設定と共用です。

- タブのドラッグ、右クリック、Alt + 左右キーで並べ替えます。ベースは常に先頭です。右にあるレイヤーほど優先されます。名前は UTF-8 で 19 バイトまでです
- **本体へ保存** でキーマップ・名前・順番を保存し、**破棄** で元に戻します。**本体から読込** は、未保存の変更も含む現在の状態を読み込みます
- Mouse を削除するときは、先にトラックボール画面の **オートマウスレイヤー** を切ります。この切り替えはすぐに保存され、Studio の破棄では戻りません。次に Mouse を選び、ごみ箱のアイコンを押します。確定すると、レイヤータップの長押し側だけが外れ、短押し側は残ります(初期設定の I キーも同様)。ほかの参照は、先に割り当て直してください
- 対応する右手側のファームウェア(v0.8.0)では、CPI とボールスクロールの感度がすぐ本体に反映され、スライダーの操作を止めると保存されます。**既定値に戻す** でファームウェアの既定値に戻ります。ほかのトラックボール設定には再ビルドが必要です
- 対応する右手側のファームウェア(v0.9.0)では、次の 2 つも設定できます。どちらもすぐ反映・保存され、**既定値に戻す** で解除できます。古いファームウェアでは操作できない表示になります
  - **精密モード**:選んだレイヤーが有効な間、カーソルの速さを 10〜100% に下げます。レイヤー 0、オートマウス、スクロール、ジェスチャーのレイヤーは選べません
  - **動き出しの速さ**:待機中にセンサーが動きを確認する間隔の上限です。速くすると、待機中の電池消費が増えます
- Mouse や追加したレイヤーを削除すると、スロットが空きます。レイヤーを追加すると、以前の内容が戻ることがあります。既存の独自ファームウェアのソースでは、レイヤー数と入力プロセッサーは元の設定のままです

### 必要なもの

- Node.js 22 以降と `pnpm`
- Rust ツールチェーン(stable)
- **Windows**:Microsoft Edge WebView2 Runtime(Windows 11 には最初から入っています)
- **macOS**:Xcode Command Line Tools(`xcode-select --install`)、macOS 12.0 以降

### 実行とビルド

```bash
cd app
pnpm install
pnpm tauri dev      # 開発モード
pnpm tauri build    # Windows:NSIS インストーラ / macOS:.app と .dmg
```

## GitHub Actions とリリース

- **ファームウェア CI**(`.github/workflows/firmware.yml`):`firmware/zmk-config/` の変更時か手動実行で、左右(標準版と 2.4GHz 対応版)と USB ドングルをビルドし、成果物として保存します
- **アプリ CI**(`.github/workflows/app.yml`):Windows と macOS で、TypeScript の型チェック、Vite のビルド、`cargo test` を実行します
- **ハードウェア CI**(`.github/workflows/hardware.yml`):非公開の回路データが混ざっていないかと、部品表が最新かを調べます
- **リリース**(`.github/workflows/release.yml`):バージョンタグ(例:`v0.3.0`)のプッシュか手動実行で、Windows の NSIS インストーラ(`M2R Console_*_x64-setup.exe`)、macOS の DMG(`M2R Console_*_aarch64.dmg`)、ファームウェアをビルドします。タグをプッシュしたときは、すべてを添付した GitHub Release を自動で公開します
  - Release の `m2r_left.uf2` と `m2r_right.uf2` は、Bluetooth と 2.4GHz ドングルの両方に対応し、Bluetooth モードで起動します。`m2r_dongle.zip` は対応するドングル用です([RF.md](firmware/zmk-config/RF.md))
  - M2R Console v0.14.0 以降も、ドングル対応の左右をビルドします。切り替えキーは、BT レイヤーの J と L が空いているときだけ追加します
  - `build.ps1` を `-Rf` なしで実行すると、Bluetooth 専用になります
- **Console の自動更新**(v0.12.0 以降):Tauri が最新の GitHub Release の `latest.json` を読み、署名を検証してから、Windows x64 の NSIS インストーラか Apple Silicon の `.app.tar.gz` をインストールします。DMG は手動インストール用です
  - リリース用のビルドは、`app/` で `pnpm tauri build --config src-tauri/updater.conf.json` を実行します。GitHub Secrets の `TAURI_SIGNING_PRIVATE_KEY` と `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` を使います
  - この 2 つは、別の安全な場所にも保管してください。移行の手当てをせずに公開鍵を変えると、インストール済みのアプリを更新できなくなります
  - 通常のローカルビルドに署名の鍵は不要です
