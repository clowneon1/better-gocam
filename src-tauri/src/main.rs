//! The desktop window. Everything else lives in the `service` crate, so Windows and Mac share it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") { let _ = w.unminimize(); let _ = w.set_focus(); }
        }))
        .setup(|app| {
            let mut config = service::Config::default();
            // For testing the window with the simulated camera.
            config.camera = std::env::var("STUDIO_CAMERA").ok();
            if let Some(d) = std::env::var_os("STUDIO_SAVE_DIR") { config.save_dir = d.into(); }
            let running = tauri::async_runtime::block_on(service::start_preferring(config, 47612))?;
            let home = running.url().parse::<tauri::Url>()?;
            let ours = home.origin();
            let title = app.config().product_name.clone().unwrap_or_default();
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(home))
                .title(title).inner_size(1360.0, 860.0).min_inner_size(960.0, 640.0)
                .on_navigation(move |u| u.origin() == ours) // never show anything but the app
                .build()?;
            app.manage(running);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("could not start the app");
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            let engine = app.state::<service::Running>().engine.clone();
            tauri::async_runtime::block_on(async move { engine.shutdown().await });
        }
    });
}
