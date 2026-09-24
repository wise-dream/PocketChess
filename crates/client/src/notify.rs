//! System notifications. Shown from a worker thread so a slow notification daemon
//! never stalls the UI. Never steals focus.

pub fn show(title: &str, body: &str) {
    let title = title.to_string();
    let body = body.to_string();
    let _ = std::thread::Builder::new()
        .name("notify".into())
        .spawn(move || {
            let mut n = notify_rust::Notification::new();
            n.summary(&title).body(&body).appname("Pocket Chess");
            #[cfg(all(unix, not(target_os = "macos")))]
            n.icon("pocket-chess")
                .hint(notify_rust::Hint::DesktopEntry("pocket-chess".into()));
            if let Err(e) = n.show() {
                tracing::debug!("notification failed: {e}");
            }
        });
}
