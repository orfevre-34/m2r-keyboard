# M2R Keyboard — ZMK Firmware & M2R Console

ZMK firmware configuration and cross-platform desktop utility (**M2R Console** for Windows & macOS) for **M2R**, a custom 43-key wireless split keyboard inspired by moNa2 (Seeed XIAO nRF52840 Plus, right-hand PMW3610 25 mm trackball, left-hand rotary encoder).

## Repository Structure

```text
m2r-keyboard/
├── firmware/
│   └── zmk-config/          # ZMK shield, keymap, custom BLE layer-notify module, Docker build script
├── hardware/                # Board outlines, 3D-printable case, BOM, dongle case
├── docs/build-guide/        # Illustrated build guide (Japanese)
├── app/                     # M2R Console (Tauri v2 + React + TypeScript + Rust / WinRT & CoreBluetooth BLE)
└── .github/workflows/       # Automated ZMK firmware & Windows/macOS Tauri release builds
```

## Hardware

![M2R](docs/build-guide/images/01-finished.jpg)

- [Build guide](docs/build-guide/README.md) (Japanese, fully CG-illustrated)
- [Bill of materials](hardware/bom/README.md) with purchase links
- [Case and board outline data](hardware/README.md)

The schematic, routing and Gerber files are not published, so the main PCB cannot be manufactured from this repository alone. Licenses are listed in [LICENSE.md](LICENSE.md).

## Firmware (`firmware/zmk-config`)

- **Board**: `xiao_ble//zmk` (Seeed XIAO nRF52840 / Plus)
- **Shields**: `m2r_left` (peripheral, rotary encoder) / `m2r_right` (central, PMW3610 trackball)
- **Features**:
  - Split BLE with central battery fetching & proxy (`CONFIG_ZMK_SPLIT_BLE_CENTRAL_BATTERY_LEVEL_PROXY`)
  - ZMK Studio over BLE GATT (`CONFIG_ZMK_STUDIO`)
  - PMW3610 trackball with auto-mouse layer, scroll layer, and 4-way gesture support (`zmk-pmw3610-driver`, `zmk-mouse-gesture`)
  - On-board RGB LED status widget (`zmk-rgbled-widget`)
  - Custom `m2r-layer-notify` Zephyr module exposing active layer notifications, output/BT profile control, Alt-hold window switcher, and live rotary encoder customization over BLE GATT

### Build Locally (Docker + PowerShell 7)

```powershell
pwsh -File firmware\zmk-config\build.ps1
```

Built `.uf2` images are written to `firmware/zmk-config/out/`:
- `m2r_left.uf2`
- `m2r_right.uf2`

Use `-Clean` to recreate the west Docker volume from scratch:

```powershell
pwsh -File firmware\zmk-config\build.ps1 -Clean
```

## USB live editing and application DFU (v0.11.0)

Install the matching firmware on each half first, using a computer that permits UF2 storage. Check your XIAO bootloader and USB descriptors on that computer before use on managed equipment. Double reset, an invalid image or an interrupted transfer may expose a storage device. Follow your organization's USB and Bluetooth policies.

For live editing, connect only the right half by USB data cable, select **USB 接続へ**, and set keyboard output to USB in the battery view for Studio. Console expects two ZMK serial ports (M2R settings and Studio). Encoder, trackball, macros and host settings use the first protocol. Active layer notifications still require BLE; battery levels come from BLE or the 2.4GHz dongle. Select **BLE 接続へ** to return to Bluetooth.

For an application update, install [uv](https://docs.astral.sh/uv/) and allow it to fetch the pinned adafruit-nrfutil and Bleak packages on first use. Build the desired half or place its release UF2 in the configured workspace's **out** directory. Put only that half in DFU mode. Within six seconds of power-on or a single reset, hold the indicated physical top-row keys for three seconds.

| Mode | Left | Right | Target |
| --- | --- | --- | --- |
| USB serial DFU | Q W T | Y U P | XIAO serial port (2886:0044, 0045 or 0064) |
| Bluetooth OTA | Q R T | Y O P | AdaDFU with XIAO nRF52840 model, on battery power |

In **ビルド & 書込**, choose the mode, select **更新先を検索**, check the target and choose the matching side. The bootloader does not report left/right identity. Keep power stable and use a trusted location for legacy BLE DFU. Both modes require compatible [Adafruit bootloader firmware](https://github.com/adafruit/Adafruit_nRF52_Bootloader), and OTA needs a compatible SoftDevice. Test on a permitted machine first. Hardware behavior has not been verified across XIAO versions.

## Desktop Utility (`app` — M2R Console)

A Windows & macOS desktop companion app built with Tauri v2, React 19, and Rust (WinRT BLE + Win32 on Windows / CoreBluetooth + Menu Bar on macOS):

- **Keymap & Macro Editor**: Visual 43-key editor synced with both `firmware/zmk-config` and live **ZMK Studio** over BLE
- **Trackball, Rotary Encoder & LED Config**: Edit PMW3610 CPI, auto-mouse, scroll scaling, 4-way gestures, per-layer rotary encoder actions (including Alt-hold window switcher with BLE live control & NVS persistence), and RGB LED thresholds
- **Connection mode** (v0.13.0+): The sidebar always shows whether the keyboard is on the 2.4GHz dongle, Bluetooth, or USB, with both battery levels. Switching to or from the dongle appears within a few seconds. This needs the dongle and right-hand firmware built from `firmware/zmk-config/m2r-rf` ([RF.md](firmware/zmk-config/RF.md)). Reading the dongle on macOS has not been tested.
- **Battery Monitor & Taskbar / Menu Bar Widget**: Live left/right BLE battery readout with an always-available Windows taskbar widget or macOS menu bar indicator
- **macOS HUD shortcut** (v0.11.2+): Allow M2R Console under System Settings → Privacy & Security → Input Monitoring, then quit and reopen the app. Press the left encoder on the base layer to show or hide the HUD. The shortcut listens for F24 from any keyboard. The menu bar HUD command also works without this permission.
- **On-keyboard macros and Bluetooth labels** (v0.10.0+): Flash the updated right half once and connect over Bluetooth. On the PC with the existing configuration, review the proposed import in Macros and Battery, then select **マクロ・接続先名を本体に保存**. Reassign old fixed macros to their new slots in Studio. Subsequent edits need no rebuild. Other PCs read the saved library on connection. Reload before editing if another PC changed it. The 512-byte library holds five UTF-8 labels and up to eight named `&kp` sequences (100 steps per sequence, four bytes per step plus metadata). Reusing a deleted slot also reuses its existing key assignments. Paired hosts can read the library; do not store secrets.
- **Keymap HUD**: Transparent always-on-top layer overlay driven by the custom `m2r-layer-notify` BLE service
- **Firmware Build & Flash**: Build both halves with Docker and transfer via USB serial DFU, Bluetooth OTA or UF2.

### On-device layers (v0.6.0)

Use the matching right-hand firmware and select the same output as the live connection (USB or BLE). Console reads the Studio keymap on connection. The standard build has nine active layers and seven spare slots. The slots share flash storage with other settings.

- Drag a tab, right-click it, or use Alt + Left/Right. Base stays first. Layers farther right take priority. Names accept up to 19 UTF-8 bytes.
- Choose **本体へ保存** to persist the keymap, names and order, or **破棄** to revert. **本体から読込** reads the live state, including pending changes.
- To remove Mouse, first switch off **オートマウスレイヤー** in the trackball view. The switch saves immediately and is independent of Studio discard. Select Mouse and click the trash icon. Confirming removes layer-tap holds while retaining taps, including the default I key. Reassign other references first.
- With the matching right-hand firmware (v0.8.0), the trackball view changes CPI and ball-scroll sensitivity on the keyboard immediately and saves it to the keyboard after you stop moving the slider. **既定値に戻す** restores the firmware defaults. Other trackball settings still need a rebuild.
- With the matching right-hand firmware (v0.9.0), the trackball view also sets a **precision mode** (cursor speed drops to 10-100% while any chosen layer is active; layers 0, auto-mouse, scroll, and gesture layers cannot be chosen) and **動き出しの速さ** (a cap on the sensor's check interval while idle; faster start-up uses more battery while idle). Both apply immediately and save to the keyboard, and **既定値に戻す** clears them. Older firmware shows these controls disabled.
- Removing Mouse or an added layer frees a slot. Adding a layer can restore previous contents. Existing custom firmware sources retain their own layer counts and input processors.

### Prerequisites

- Node.js 22+ & `pnpm`
- Rust toolchain (stable)
- **Windows**: Microsoft Edge WebView2 Runtime (pre-installed on Windows 11)
- **macOS**: Xcode Command Line Tools (`xcode-select --install`), macOS 12.0+

### Run & Build Locally

```bash
cd app
pnpm install
pnpm tauri dev      # Development mode
pnpm tauri build    # Windows: NSIS installer / macOS: .app & .dmg
```

## GitHub Actions & Releases

- **Firmware CI** (`.github/workflows/firmware.yml`): Automatically builds both halves (standard and 2.4GHz-capable) and the USB dongle when files under `firmware/zmk-config/` change (or via manual dispatch) and uploads them as workflow artifacts.
- **App CI** (`.github/workflows/app.yml`): Runs TypeScript checks, Vite build, and `cargo test` on Windows and macOS.
- **Release** (`.github/workflows/release.yml`): Pushing a version tag (e.g. `v0.3.0`) or running manually builds the Windows NSIS installer (`M2R Console_*_x64-setup.exe`), macOS DMG (`M2R Console_*_aarch64.dmg`), and the firmware. The release `m2r_left.uf2` / `m2r_right.uf2` support both Bluetooth and the 2.4GHz dongle and start in Bluetooth mode; `m2r_dongle.zip` is the matching dongle image ([RF.md](firmware/zmk-config/RF.md)). M2R Console v0.14.0+ also builds dongle-capable halves; it adds the switch keys to J and L on the BT layer only where those keys are unassigned. Running `build.ps1` without `-Rf` gives Bluetooth-only firmware. Tag pushes automatically publish a GitHub Release with all assets attached.
- **Console self-updates** (v0.12.0+): Tauri reads `latest.json` from the latest GitHub Release and verifies the signed Windows x64 NSIS installer or Apple Silicon `.app.tar.gz` before installation. The DMG remains available for manual installation. Release builds use `pnpm tauri build --config src-tauri/updater.conf.json` in `app/` with `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` from GitHub Secrets. Keep a separate secure backup of both; changing the public key without a migration breaks updates for existing installations. Ordinary local builds do not need signing credentials.
