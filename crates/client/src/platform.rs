//! Small platform services that egui/eframe do not cover on Android.

/// Insets of system bars (status bar, navigation bar, display cutout) and the on-screen
/// keyboard, in physical pixels: `[top, right, bottom, left]`. Zero on desktop.
pub fn safe_insets_px() -> [f32; 4] {
    #[cfg(target_os = "android")]
    {
        match android::insets() {
            Ok(i) => i,
            Err(e) => {
                tracing::debug!("insets: {e}");
                [0.0; 4]
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    [0.0; 4]
}

/// Android: the `android.app.Activity` (a JNI global reference owned by android-activity).
/// `ndk_context` only knows the Application, which has no window and so no insets.
#[cfg(target_os = "android")]
pub fn set_android_activity(activity: *mut std::ffi::c_void) {
    android::ACTIVITY.store(activity as usize, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(target_os = "android")]
pub(crate) mod android {
    use jni::JNIEnv;
    use jni::objects::JObject;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub(super) static ACTIVITY: AtomicUsize = AtomicUsize::new(0);

    /// Runs `f` with a JNI env attached to this thread and the app's Activity.
    pub fn with_activity<T>(
        f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
    ) -> Result<T, String> {
        let ctx = ndk_context::android_context();
        // SAFETY: android-activity fills ndk_context with the process JavaVM and the Activity.
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
        let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
        // A global reference owned by android-activity (or ndk_context as a fallback);
        // JObject does not delete it on drop.
        let raw = match ACTIVITY.load(Ordering::Relaxed) {
            0 => ctx.context() as usize,
            a => a,
        };
        let activity = unsafe { JObject::from_raw(raw as jni::sys::jobject) };
        let res = env.with_local_frame(32, |env| f(env, &activity));
        if res.is_err() && env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        res.map_err(|e| e.to_string())
    }

    pub fn insets() -> Result<[f32; 4], String> {
        with_activity(|env, activity| {
            let window = env
                .call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?
                .l()?;
            let decor = env
                .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?
                .l()?;
            let insets = env
                .call_method(
                    &decor,
                    "getRootWindowInsets",
                    "()Landroid/view/WindowInsets;",
                    &[],
                )?
                .l()?;
            if insets.is_null() {
                return Ok([0.0; 4]);
            }
            // The legacy "system window" insets cover status/navigation bars, cutouts and the IME.
            let mut out = [0.0; 4];
            for (i, m) in [
                "getSystemWindowInsetTop",
                "getSystemWindowInsetRight",
                "getSystemWindowInsetBottom",
                "getSystemWindowInsetLeft",
            ]
            .iter()
            .enumerate()
            {
                out[i] = env.call_method(&insets, *m, "()I", &[])?.i()? as f32;
            }
            Ok(out)
        })
    }
}
