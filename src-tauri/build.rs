fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "navigate_to",
            "go_back",
            "go_forward",
            "reload_page",
            "go_home",
        ]),
    ))
    .unwrap();
}
