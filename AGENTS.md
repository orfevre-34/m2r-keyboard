# M2R Keyboard プロジェクト運用ルール

## 変更後の自動アップデート運用

このリポジトリ（`m2r-keyboard`）でアプリ（`app/`）またはファームウェア（`firmware/zmk-config/`）を変更した際は、ユーザーから明示的な指示がなくても以下を一貫して実施すること。

1. **検証**:
   - フロントエンド変更時: `app/` で `pnpm build`（型チェック + ビルド）を実行する。
   - Rust 変更時: `cargo test --manifest-path app/src-tauri/Cargo.toml` を実行する。
   - ファームウェア変更時: `pwsh -File firmware\zmk-config\build.ps1` でビルドを確認する。
2. **ローカル M2R Console の自動更新**（`app/` または同梱テンプレートに影響する変更時）:
   - バージョン（`app/package.json`, `app/src-tauri/tauri.conf.json`, `app/src-tauri/Cargo.toml`, `app/src-tauri/Cargo.lock`）を適切にインクリメントする。
   - `app/` で `pnpm tauri build` を実行し、ローカル環境に合わせて上書きインストールして `M2R Console` を再起動する:
     - **Windows**: 生成された NSIS インストーラを `/S` でサイレント上書きインストールして再起動する。
     - **macOS**: `APPLE_SIGNING_IDENTITY="M2R Console Signing" pnpm tauri build` でビルドする(ad-hoc 署名だと入力監視の許可が外れ、ドングルを読めなくなる。詳細は `docs/development.md` の「macOS のコード署名と入力監視」)。`codesign -dr -` で `certificate leaf = H"36bc888f…"` を確かめてから、生成された `M2R Console.app` を `/Applications/M2R Console.app` に上書き配置して `open -a "M2R Console"` で再起動する。
3. **Git コミット・プッシュ・GitHub Release 更新**:
   - 変更をコミット・プッシュし、対応するバージョンタグ（`vX.Y.Z`）をプッシュして GitHub Release（`.github/workflows/release.yml`）の公開まで確認する。
