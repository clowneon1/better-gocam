//! The desktop window and the tray icon. Everything else lives in the `service` crate, so Windows and Mac share it.
//! Closing the window frees its memory. The camera stays available to other apps until the user picks Quit.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{menu::{Menu, MenuItem}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}, AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Shows the window, or makes a new one. On its own thread, because making a window inside an event handler can hang on Windows.
fn open(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(w) = app.get_webview_window("main") { let _ = w.unminimize(); let _ = w.set_focus(); return; }
        let Ok(home) = app.state::<service::Running>().url().parse::<tauri::Url>() else { return };
        let ours = home.origin();
        let title = app.config().product_name.clone().unwrap_or_default();
        let _ = WebviewWindowBuilder::new(&app, "main", WebviewUrl::External(home))
            .title(title).inner_size(1360.0, 860.0).min_inner_size(960.0, 640.0)
            .on_navigation(move |u| u.origin() == ours) // never show anything but the app
            .build();
    });
}

/// A red dot on the tray icon while a camera is connected.
fn show_connection(tray: tauri::tray::TrayIcon, engine: std::sync::Arc<service::Engine>, icon: Option<tauri::image::Image<'static>>, name: String) {
    tauri::async_runtime::spawn(async move {
        let (mut rx, mut had) = (engine.watch(), false);
        loop {
            let on = rx.borrow_and_update().connected;
            if on != had {
                had = on;
                let _ = tray.set_tooltip(Some(if on { format!("{name}: camera connected") } else { name.clone() }));
                if let Some(i) = &icon {
                    let new = if on { tauri::image::Image::new_owned(service::red_dot(i.rgba(), i.width(), i.height()), i.width(), i.height()) } else { i.clone() };
                    let _ = tray.set_icon(Some(new));
                }
            }
            if rx.changed().await.is_err() { return; }
        }
    });
}

/// Keeps hotkeys and starting with the computer as the user set them in the window. `test` uses other keys and leaves the computer's start alone.
fn follow(app: AppHandle, test: bool) {
    let keys = if test { "Ctrl+Alt+Shift" } else { "Ctrl+Alt" };
    let engine = app.state::<service::Running>().engine.clone();
    if !test { engine.set_autostart(app.autolaunch().is_enabled().unwrap_or(false)); }
    tauri::async_runtime::spawn(async move {
        let mut rx = engine.watch();
        let (mut had, mut start) = (None, engine.snapshot().autostart);
        loop {
            let (want, auto, leave) = { let s = rx.borrow_and_update(); (s.hotkeys.then(|| s.own_presets.len().min(9)), s.autostart, s.installing) };
            if leave { app.exit(0); return; } // the installer opens the new version
            if want != had {
                had = want;
                let hot = app.global_shortcut();
                let _ = hot.unregister_all();
                let mut taken = vec![];
                for which in want.into_iter().flat_map(|n| (0..n).map(Some).chain([None])) {
                    let key = format!("{keys}+{}", which.map_or("F".into(), |i| (i + 1).to_string()));
                    let e = engine.clone();
                    let done = hot.on_shortcut(key.as_str(), move |_, _, event| if event.state == ShortcutState::Pressed {
                        let e = e.clone();
                        tauri::async_runtime::spawn(async move { let _ = e.hotkey(which).await; });
                    });
                    if done.is_err() { taken.push(key); }
                }
                engine.set_desktop_note(if taken.is_empty() { String::new() } else { format!("Already used by another app: {}.", taken.join(", ")) });
            }
            if auto != start && !test {
                let a = app.autolaunch();
                if (if auto { a.enable() } else { a.disable() }).is_ok() { start = auto; } else { engine.set_autostart(start); engine.set_desktop_note("Starting with the computer could not be changed.".into()); }
            }
            if rx.changed().await.is_err() { return; }
        }
    });
}

fn main() {
    let asked = |a: &str| std::env::args().any(|x| x == a);
    if asked("--remove-camera") { std::process::exit(service::remove_camera().is_err() as i32); }
    let quit = asked("--quit"); // asks the copy that is already running to close properly
    // For testing the window with the simulated camera. A test runs beside the user's own copy, so it gets another name and other ports.
    let test = std::env::var("STUDIO_CAMERA").ok();
    let port = |n: &str, or: u16| std::env::var(n).ok().and_then(|p| p.parse().ok()).unwrap_or(or);
    let hidden = asked("--hidden"); // started with the computer: only the tray icon
    let mut context = tauri::generate_context!();
    let testing = test.is_some();
    if testing { context.config_mut().identifier += ".test"; }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| if args.iter().any(|a| a == "--quit") { app.exit(0) } else { open(app) }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .setup(move |app| {
            if quit { std::process::exit(0); } // nothing was running
            let mut config = service::Config::default();
            config.desktop = true;
            config.updates = if testing { std::env::var("STUDIO_UPDATES").ok().map(|u| service::Updates::test(&u)) } else { Some(service::Updates::github()) };
            config.camera = test;
            config.preview_port = port("STUDIO_PREVIEW_PORT", config.preview_port);
            config.data_dir = std::env::var_os("STUDIO_DATA_DIR").map(Into::into);
            // Only the real app adds a camera to Windows and uses the user's settings, not a test of it.
            if config.camera.is_none() { config.output = service::Output::System; config.data_dir = service::data_dir(); }
            if let Some(d) = std::env::var_os("STUDIO_SAVE_DIR") { config.save_dir = d.into(); }
            app.manage(tauri::async_runtime::block_on(service::start_preferring(config, port("STUDIO_PORT", 47612)))?);

            let name = app.config().product_name.clone().unwrap_or_default();
            let menu = Menu::with_items(app, &[&MenuItem::with_id(app, "open", format!("Open {name}"), true, None::<&str>)?, &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?])?;
            let mut tray = TrayIconBuilder::with_id("main").tooltip(name).menu(&menu).show_menu_on_left_click(false)
                .on_menu_event(|app, e| if e.id() == "quit" { app.exit(0) } else { open(app) })
                .on_tray_icon_event(|t, e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { open(t.app_handle()) });
            if let Some(i) = app.default_window_icon() { tray = tray.icon(i.clone()); }
            show_connection(tray.build(app)?, app.state::<service::Running>().engine.clone(), app.default_window_icon().map(|i| i.clone().to_owned()), app.config().product_name.clone().unwrap_or_default());
            follow(app.handle().clone(), testing);
            if !hidden { open(app.handle()); }
            Ok(())
        })
        .build(context)
        .expect("could not start the app");
    app.run(|app, event| match event {
        // The last window closed: stay in the tray. Quit comes with a code.
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        RunEvent::Exit => {
            let engine = app.state::<service::Running>().engine.clone();
            tauri::async_runtime::block_on(async move { engine.shutdown().await });
        }
        _ => {}
    });
}
