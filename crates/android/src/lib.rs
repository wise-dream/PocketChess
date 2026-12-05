//! Android entry point: NativeActivity loads `libpocket_chess.so` and calls `android_main`.
//! The whole app is the shared `client` crate; this file only wires it to Android.
#![cfg(target_os = "android")]

use winit::platform::android::activity::AndroidApp;

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("PocketChess"),
    );
    // Settings, window state and crash.log live in the app's private storage.
    if let Some(dir) = app.internal_data_path() {
        // SAFETY: set before any other thread is started.
        unsafe { std::env::set_var("POCKET_CHESS_CONFIG_DIR", dir) };
    }
    client::install_crash_log();
    client::platform::set_android_activity(app.activity_as_ptr());

    let settings = client::settings::Settings::load();
    let options = eframe::NativeOptions {
        android_app: Some(app),
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "Pocket Chess",
        options,
        Box::new(move |cc| Ok(Box::new(client::EframeApp::new(cc, settings)))),
    ) {
        client::write_crash_log(&format!("could not start: {e}"));
    }
}
