fn main() {
    // Builds de desenvolvimento (debug) usam outro identificador do app. Assim
    // ficam com pastas de dados próprias (~/.config/app.idledeck.desktop.dev etc.)
    // e nunca tocam nas contas do Idle Deck instalado, mesmo rodando ao mesmo tempo.
    if std::env::var("PROFILE").as_deref() == Ok("debug") {
        let mut config: serde_json::Value = std::env::var("TAURI_CONFIG")
            .ok()
            .and_then(|c| serde_json::from_str(&c).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        config["identifier"] = "app.idledeck.desktop.dev".into();
        let config = config.to_string();
        // Para o tauri-build (este processo) e para o generate_context! (rustc).
        std::env::set_var("TAURI_CONFIG", &config);
        println!("cargo:rustc-env=TAURI_CONFIG={config}");
    }
    println!("cargo:rerun-if-env-changed=TAURI_CONFIG");
    tauri_build::build()
}
