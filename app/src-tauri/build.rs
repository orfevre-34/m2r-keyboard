fn main() {
    // アイコン差し替え時に resource.lib と埋め込みアイコンを確実に再生成する
    println!("cargo:rerun-if-changed=icons");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.icns");
    println!("cargo:rerun-if-changed=icons/32x32.png");
    println!("cargo:rerun-if-changed=icons/128x128.png");
    println!("cargo:rerun-if-changed=icons/128x128@2x.png");

    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/macos_ble.m");
        println!("cargo:rerun-if-changed=src/macos_hud.m");
        println!("cargo:rustc-link-lib=framework=IOKit");
        println!("cargo:rerun-if-changed=Info.plist");
        cc::Build::new()
            .file("src/macos_ble.m")
            .file("src/macos_hud.m")
            .flag("-fobjc-arc")
            .compile("m2r_macos_ble");
        println!("cargo:rustc-link-lib=framework=CoreBluetooth");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }

    // WS_EX_LAYERED を子ウィンドウで使うため Windows への対応を宣言します。
    println!("cargo:rerun-if-changed=windows-app-manifest.xml");
    let windows = tauri_build::WindowsAttributes::new()
        .app_manifest(include_str!("windows-app-manifest.xml"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("Tauri build failed");
}
