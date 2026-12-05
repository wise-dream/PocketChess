//! Clipboard. On desktop egui/eframe handle it (Ctrl+C/Ctrl+V work in text fields too);
//! on Android eframe has no clipboard, so the Java `ClipboardManager` is called through JNI.

/// Puts text on the system clipboard.
pub fn set(ctx: &egui::Context, text: String) {
    #[cfg(target_os = "android")]
    {
        let _ = ctx;
        if let Err(e) = android::set(&text) {
            tracing::warn!("clipboard set failed: {e}");
        }
    }
    #[cfg(not(target_os = "android"))]
    ctx.copy_text(text);
}

/// Reads text from the system clipboard. Only needed (and implemented) on Android, where egui
/// text fields have no paste menu; desktop users paste with Ctrl+V.
pub fn get() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        match android::get() {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("clipboard get failed: {e}");
                None
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    None
}

#[cfg(target_os = "android")]
mod android {
    use crate::platform::android::with_activity;
    use jni::objects::{JString, JValue};

    type R<T> = Result<T, String>;

    fn manager<'a>(
        env: &mut jni::JNIEnv<'a>,
        activity: &jni::objects::JObject,
    ) -> jni::errors::Result<jni::objects::JObject<'a>> {
        let name = env.new_string("clipboard")?;
        env.call_method(
            activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&name)],
        )?
        .l()
    }

    pub fn set(text: &str) -> R<()> {
        with_activity(|env, activity| {
            let manager = manager(env, activity)?;
            let label = env.new_string("Pocket Chess")?;
            let value = env.new_string(text)?;
            let clip = env
                .call_static_method(
                    "android/content/ClipData",
                    "newPlainText",
                    "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                    &[JValue::Object(&label), JValue::Object(&value)],
                )?
                .l()?;
            env.call_method(
                &manager,
                "setPrimaryClip",
                "(Landroid/content/ClipData;)V",
                &[JValue::Object(&clip)],
            )?;
            Ok(())
        })
    }

    pub fn get() -> R<Option<String>> {
        with_activity(|env, activity| {
            let manager = manager(env, activity)?;
            let clip = env
                .call_method(
                    &manager,
                    "getPrimaryClip",
                    "()Landroid/content/ClipData;",
                    &[],
                )?
                .l()?;
            if clip.is_null() {
                return Ok(None);
            }
            let count = env.call_method(&clip, "getItemCount", "()I", &[])?.i()?;
            if count < 1 {
                return Ok(None);
            }
            let item = env
                .call_method(
                    &clip,
                    "getItemAt",
                    "(I)Landroid/content/ClipData$Item;",
                    &[JValue::Int(0)],
                )?
                .l()?;
            let chars = env
                .call_method(
                    &item,
                    "coerceToText",
                    "(Landroid/content/Context;)Ljava/lang/CharSequence;",
                    &[JValue::Object(activity)],
                )?
                .l()?;
            if chars.is_null() {
                return Ok(None);
            }
            let s = env
                .call_method(&chars, "toString", "()Ljava/lang/String;", &[])?
                .l()?;
            let s: String = env.get_string(&JString::from(s))?.into();
            Ok(Some(s))
        })
    }
}
