# 開発者向けの説明

## リポジトリの構成

| フォルダ | 内容 |
|---|---|
| `firmware/zmk-config/` | ZMK の shield、キーマップ、独自のモジュール、ビルド用スクリプト |
| `app/` | M2R Console(Tauri v2、React 19、TypeScript、Rust) |
| `hardware/` | 基板の外形、ケース、部品表、ドングルケース |
| `docs/` | 使い方とビルドガイド |
| `tools/` | 図の生成と、ハードウェアデータの検査 |
| `.github/workflows/` | 自動ビルドとリリース |

## ファームウェア

- **ボード**:`xiao_ble//zmk`(Seeed XIAO nRF52840 / Plus)
- **shield**:`m2r_left`(ペリフェラル、ロータリーエンコーダ)、`m2r_right`(セントラル、PMW3610 トラックボール)
- **外部モジュール**:`zmk-pmw3610-driver`、`zmk-mouse-gesture`、`zmk-rgbled-widget`
- **`m2r-layer-notify`**:独自の Zephyr モジュール。有効なレイヤーの通知、出力先と BT プロファイルの操作、Bluetooth での更新のための再起動、Alt を押し続けるウィンドウ切り替え、ロータリーエンコーダのライブ設定を BLE GATT で提供する
- **`m2r-rf`**:2.4GHz 通信と、ドングル経由の更新のモジュール([RF.md](../firmware/zmk-config/RF.md))

左の電池残量の中継には `CONFIG_ZMK_SPLIT_BLE_CENTRAL_BATTERY_LEVEL_PROXY`、BLE GATT 経由の Studio には `CONFIG_ZMK_STUDIO` を使います。

USB では、シリアルポートが 2 つ(M2R 設定用と Studio 用)現れます。エンコーダ、トラックボール、マクロ、接続先の設定は、M2R 設定用を使います。

### ビルド

macOS の M2R Console は Docker を直接使います。Docker Desktop が停止中なら、**ビルド & 書込** でビルドを選び、**Docker Desktop を起動して再試行** を押してください。初回は Docker Desktop の初期設定を完了してください。

次のスクリプトを使う場合は Docker と PowerShell 7 が必要です。

```powershell
pwsh -File firmware\zmk-config\build.ps1          # Bluetooth 専用
pwsh -File firmware\zmk-config\build.ps1 -Rf      # 2.4GHz 対応とドングル
pwsh -File firmware\zmk-config\build.ps1 -Clean   # west のボリュームを最初から作り直す
```

`firmware/zmk-config/out/` に出力されます。M2R Console からビルドした場合も、2.4GHz に対応します。接続方法を切り替えるキーは、BT レイヤーの下段の 5 キー(ドングル 1〜5)が空いているときだけ追加されます。下段の右端の BT_CLR は 1 つ上へ移します。

M2R Console は、利用者の PC に展開した zmk-config を、起動時とビルドの前に次のように更新します。

- **内蔵モジュールと `m2r-live.dtsi`**:常に新しい版で上書きします。
- **`conf`**:前回配った内容の控え(`.m2r-base/`)と比べ、利用者が変えていない値と、足りない項目だけを新しくします。
- **`m2r.keymap` と `m2r_right.overlay`**:上書きしません。後から加えた機能は、ビルドの前に `app/src-tauri/src/zmk_config.rs` の `prepare_for_build` が補います。この 2 つに機能を加えたときは、移行処理も加えてください。忘れると `first_release_files_gain_every_feature` のテストが失敗します。

2.4GHz の通信と更新の処理は、実機がなくても試せます。

```powershell
docker run --rm -v "${PWD}\firmware\zmk-config\m2r-rf:/m2r-rf:ro" zmkfirmware/zmk-build-arm:stable bash /m2r-rf/tests/run.sh
```

独自に変更したファームウェアでは、レイヤー数と入力プロセッサーはそのソースの設定に従います。

## M2R Console

Windows では WinRT の BLE と Win32、macOS では CoreBluetooth を使います。

**必要なもの**

- Node.js 22 以降と `pnpm`
- Rust ツールチェーン(stable)
- Windows:Microsoft Edge WebView2 Runtime
- macOS:Xcode Command Line Tools(`xcode-select --install`)、macOS 12.0 以降

```bash
cd app
pnpm install
pnpm tauri dev      # 開発モード
pnpm tauri build    # Windows:NSIS インストーラ / macOS:.app と .dmg
```

Bluetooth OTA の処理(`src-tauri/src/dfu.py`)は、模擬のブートローダーで試せます。

```bash
cd app/src-tauri
uv run --no-project --with adafruit-nrfutil==0.5.3.post16 --with bleak==1.1.1 python tests/test_dfu.py
```

## 自動ビルドとリリース

| ワークフロー | 内容 |
|---|---|
| `firmware.yml` | 左右(Bluetooth 専用と 2.4GHz 対応)、`settings_reset`、ドングルをビルドする |
| `app.yml` | Windows と macOS で、型チェック、ビルド、`cargo test` を実行する |
| `hardware.yml` | 非公開の回路データが含まれていないかと、部品表が最新かを検査する |
| `release.yml` | アプリとファームウェアをビルドし、GitHub Release を公開する |

`v0.3.0` のようなバージョンタグを push すると、Release が自動で公開されます。手動で実行した場合は、ビルドだけを行います。

### アプリの自動更新

アプリは最新の Release の `latest.json` を読み、署名を検証してから更新します。Windows は NSIS インストーラ、macOS は `.app.tar.gz` を使います。

署名付きのビルドは、`app/` で次のコマンドを実行します。通常のビルドに署名の鍵は不要です。

```bash
pnpm tauri build --config src-tauri/updater.conf.json
```

- GitHub Secrets に `TAURI_SIGNING_PRIVATE_KEY` と `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` を登録する
- この 2 つは、別の安全な場所にも保管する。移行の準備をせずに公開鍵を変えると、インストール済みのアプリを更新できなくなる

### macOS のコード署名と入力監視

macOS 版は、自己署名のコード署名証明書「M2R Console Signing」で署名します。ドングルの状態を読むには「入力監視」の許可が必要で、macOS はこの許可を署名ごとに記録します。ad-hoc 署名のままだとビルドのたびに署名が変わり、更新するたびに許可が外れます。同じ証明書で署名すれば、更新後も許可が残ります。

- ローカルでビルドするときは、証明書をログインキーチェーンに入れたうえで、`APPLE_SIGNING_IDENTITY="M2R Console Signing" pnpm tauri build` を実行する。証明書がない環境では、この変数を付けずにビルドする(ad-hoc 署名になる)
- `release.yml` は、GitHub Secrets の `M2R_MACOS_CERTIFICATE`(`.p12` を Base64 にしたもの)と `M2R_MACOS_CERTIFICATE_PASSWORD` を一時キーチェーンに取り込んで署名する
- 署名を確かめるには `codesign -dr - "M2R Console.app"` を実行する。`certificate leaf = H"36bc888f121a869962f400c30f65bbd6961fb3b9"` が含まれていれば、この証明書で署名されている
- 証明書を作り直すと署名が変わるので、利用者は入力監視の許可をやり直す必要がある。`.p12` とパスワードは別の安全な場所にも保管する
