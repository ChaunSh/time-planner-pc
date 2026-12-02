//! Native Android JNI bridges for AppWidget, dynamic wallpaper colors,
//! system bar harmonization, validated external URL opening, and mDNS multicast locks.

#[cfg(target_os = "android")]
fn with_android_class<T, F>(class_name: &str, f: F) -> Result<T, String>
where
    F: FnOnce(&mut jni::JNIEnv<'_>, &jni::objects::JObject<'_>, jni::objects::JClass<'_>) -> jni::errors::Result<T>,
{
    use jni::{
        objects::{JClass, JObject, JValue},
        JavaVM,
    };
    let context = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }
        .map_err(|_| "Android JNI VM unavailable".to_string())?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|_| "Android JNI thread attach failed".to_string())?;
    let activity = unsafe { JObject::from_raw(context.context().cast()) };
    let result = (|| -> jni::errors::Result<T> {
        let loader = env
            .call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        let name = env.new_string(class_name)?;
        let class = env
            .call_method(
                loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        f(&mut env, &activity, JClass::from(class))
    })();
    if result.is_err() {
        let _ = env.exception_clear();
    }
    result.map_err(|_| format!("Android bridge call failed for {class_name}"))
}

#[cfg(target_os = "android")]
pub fn take_destination() -> Result<Option<i64>, String> {
    use jni::objects::JString;
    let value = with_android_class("com.courseplanner.desktop.WidgetNavigation", |env, _, class| {
        let result = env
            .call_static_method(class, "take", "()Ljava/lang/String;", &[])?
            .l()?;
        if result.is_null() {
            Ok(None)
        } else {
            Ok(Some(String::from(env.get_string(&JString::from(result))?)))
        }
    })
    .map_err(|_| "Widget navigation unavailable".to_string())?;
    Ok(value
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| (0..=4_102_444_800_000).contains(v)))
}

#[cfg(target_os = "android")]
pub fn take_page_destination() -> Result<Option<String>, String> {
    use jni::objects::JString;
    let value = with_android_class("com.courseplanner.desktop.WidgetNavigation", |env, _, class| {
        let result = env
            .call_static_method(class, "takePage", "()Ljava/lang/String;", &[])?
            .l()?;
        if result.is_null() {
            Ok(None)
        } else {
            Ok(Some(String::from(env.get_string(&JString::from(result))?)))
        }
    })
    .map_err(|_| "Widget navigation unavailable".to_string())?;
    Ok(value.filter(|page| matches!(page.as_str(), "calendar" | "courses" | "activities" | "canvas" | "settings")))
}

#[cfg(target_os = "android")]
pub fn notify_schedule_change() -> Result<(), String> {
    use jni::objects::JValue;
    with_android_class("com.courseplanner.desktop.WidgetNavigation", |env, activity, class| {
        env.call_static_method(
            class,
            "markScheduleDirty",
            "(Landroid/content/Context;)V",
            &[JValue::Object(activity)],
        )?;
        Ok(())
    })
    .map_err(|_| "Widget update unavailable".to_string())
}

#[cfg(not(target_os = "android"))]
pub fn notify_schedule_change() -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "android")]
pub fn refresh_widgets() -> Result<(), String> {
    use jni::objects::JValue;
    with_android_class("com.courseplanner.desktop.AndroidSystemBridge", |env, activity, class| {
        env.call_static_method(
            class,
            "refreshWidgets",
            "(Landroid/content/Context;)V",
            &[JValue::Object(activity)],
        )?;
        Ok(())
    })
    .map_err(|_| "Widget refresh unavailable".to_string())
}

#[cfg(target_os = "android")]
pub fn widget_status() -> Result<(i32, bool), String> {
    use jni::objects::JValue;
    with_android_class("com.courseplanner.desktop.AndroidSystemBridge", |env, activity, class| {
        let count = env
            .call_static_method(
                &class,
                "widgetCount",
                "(Landroid/content/Context;)I",
                &[JValue::Object(activity)],
            )?
            .i()?;
        let can_pin = env
            .call_static_method(
                &class,
                "canPinWidget",
                "(Landroid/content/Context;)Z",
                &[JValue::Object(activity)],
            )?
            .z()?;
        Ok((count, can_pin))
    })
}

#[cfg(target_os = "android")]
pub fn request_pin_widget() -> Result<bool, String> {
    use jni::objects::JValue;
    with_android_class("com.courseplanner.desktop.AndroidSystemBridge", |env, activity, class| {
        env.call_static_method(
            class,
            "requestPinWidget",
            "(Landroid/content/Context;)Z",
            &[JValue::Object(activity)],
        )?
        .z()
    })
}

#[cfg(target_os = "android")]
pub fn open_external_url(url: &str) -> Result<(), String> {
    use jni::objects::JValue;
    let opened = with_android_class(
        "com.courseplanner.desktop.AndroidSystemBridge",
        |env, activity, class| {
            let j_url = env.new_string(url)?;
            env.call_static_method(
                class,
                "openExternalUrl",
                "(Landroid/content/Context;Ljava/lang/String;)Z",
                &[JValue::Object(activity), JValue::Object(&j_url)],
            )?
            .z()
        },
    )?;
    if opened {
        Ok(())
    } else {
        Err("Cannot open the system browser".to_string())
    }
}

#[cfg(target_os = "android")]
pub fn read_dynamic_palette() -> Result<Option<String>, String> {
    use jni::objects::{JString, JValue};
    with_android_class("com.courseplanner.desktop.AndroidDynamicColor", |env, activity, class| {
        let result = env
            .call_static_method(
                class,
                "readPaletteJson",
                "(Landroid/content/Context;)Ljava/lang/String;",
                &[JValue::Object(activity)],
            )?
            .l()?;
        if result.is_null() {
            Ok(None)
        } else {
            Ok(Some(String::from(env.get_string(&JString::from(result))?)))
        }
    })
}

#[cfg(target_os = "android")]
pub fn set_system_bars(surface_hex: &str, is_dark: bool) -> Result<(), String> {
    use jni::objects::JValue;
    with_android_class("com.courseplanner.desktop.AndroidSystemBridge", |env, _, class| {
        let j_hex = env.new_string(surface_hex)?;
        env.call_static_method(
            class,
            "setSystemBars",
            "(Ljava/lang/String;Z)V",
            &[JValue::Object(&j_hex), JValue::Bool(if is_dark { 1 } else { 0 })],
        )?;
        Ok(())
    })
}

#[cfg(target_os = "android")]
pub fn local_network_available() -> Result<bool, String> {
    use jni::objects::JValue;
    with_android_class("com.courseplanner.desktop.LanNetwork", |env, activity, class| {
        env.call_static_method(
            class,
            "available",
            "(Landroid/content/Context;)Z",
            &[JValue::Object(activity)],
        )?
        .z()
    })
    .map_err(|_| "Network state unavailable".to_string())
}

#[cfg(target_os = "android")]
pub fn scan_qr_code() -> Result<Option<String>, String> {
    use jni::objects::JString;
    with_android_class("com.courseplanner.desktop.AndroidSystemBridge", |env, _, class| {
        let result = env
            .call_static_method(class, "scanQrCode", "()Ljava/lang/String;", &[])?
            .l()?;
        if result.is_null() {
            Ok(None)
        } else {
            Ok(Some(String::from(env.get_string(&JString::from(result))?)))
        }
    })
}

#[cfg(target_os = "android")]
pub fn has_notification_permission() -> Result<bool, String> {
    use jni::objects::JValue;
    with_android_class("com.courseplanner.desktop.AndroidSystemBridge", |env, activity, class| {
        env.call_static_method(
            class,
            "hasNotificationPermission",
            "(Landroid/content/Context;)Z",
            &[JValue::Object(activity)],
        )?
        .z()
    })
}

#[cfg(target_os = "android")]
pub fn request_notification_permission() -> Result<bool, String> {
    with_android_class("com.courseplanner.desktop.AndroidSystemBridge", |env, _, class| {
        env.call_static_method(class, "requestNotificationPermission", "()Z", &[])?
            .z()
    })
}

#[cfg(target_os = "android")]
pub fn sync_reminders() -> Result<(), String> {
    use jni::objects::JValue;
    with_android_class("com.courseplanner.desktop.AndroidSystemBridge", |env, activity, class| {
        env.call_static_method(
            class,
            "syncReminders",
            "(Landroid/content/Context;)V",
            &[JValue::Object(activity)],
        )?;
        Ok(())
    })
}

#[cfg(target_os = "android")]
pub fn send_test_notification(title: &str, body: &str) -> Result<bool, String> {
    use jni::objects::JValue;
    with_android_class("com.courseplanner.desktop.AndroidSystemBridge", |env, activity, class| {
        let j_title = env.new_string(title)?;
        let j_body = env.new_string(body)?;
        env.call_static_method(
            class,
            "sendTestNotification",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Z",
            &[
                JValue::Object(activity),
                JValue::Object(&j_title),
                JValue::Object(&j_body),
            ],
        )?
        .z()
    })
}

#[cfg(target_os = "android")]
pub struct MulticastLockGuard;

#[cfg(target_os = "android")]
pub fn acquire_multicast_lock() -> MulticastLockGuard {
    use jni::objects::JValue;
    let _ = with_android_class("com.courseplanner.desktop.LanNetwork", |env, activity, class| {
        env.call_static_method(
            class,
            "acquireMulticastLock",
            "(Landroid/content/Context;)V",
            &[JValue::Object(activity)],
        )?;
        Ok(())
    });
    MulticastLockGuard
}

#[cfg(target_os = "android")]
impl Drop for MulticastLockGuard {
    fn drop(&mut self) {
        let _ = with_android_class("com.courseplanner.desktop.LanNetwork", |env, _, class| {
            env.call_static_method(class, "releaseMulticastLock", "()V", &[])?;
            Ok(())
        });
    }
}
