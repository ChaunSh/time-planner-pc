//! Consume explicit Android widget destinations without exposing arbitrary intents to the webview.
#[cfg(target_os = "android")]
pub fn take_destination() -> Result<Option<i64>, String> {
    use jni::{objects::{JClass, JObject, JString, JValue}, JavaVM};
    let context = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }.map_err(|_| "Widget navigation unavailable")?;
    let mut env = vm.attach_current_thread().map_err(|_| "Widget navigation unavailable")?;
    let activity = unsafe { JObject::from_raw(context.context().cast()) };
    let result = (|| -> jni::errors::Result<Option<String>> {
        let loader = env.call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let name = env.new_string("com.courseplanner.desktop.WidgetNavigation")?;
        let class = env.call_method(loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
        let result = env.call_static_method(JClass::from(class), "take", "()Ljava/lang/String;", &[])?.l()?;
        if result.is_null() { Ok(None) } else { Ok(Some(env.get_string(&JString::from(result))?.into())) }
    })();
    if result.is_err() { let _ = env.exception_clear(); }
    let value = result.map_err(|_| "Widget navigation unavailable".to_string())?;
    Ok(value.and_then(|v| v.parse::<i64>().ok()).filter(|v| (0..=4_102_444_800_000).contains(v)))
}

#[cfg(target_os = "android")]
pub fn notify_schedule_change() -> Result<(), String> {
    use jni::{objects::{JClass, JObject, JValue}, JavaVM};
    let context = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }.map_err(|_| "Widget update unavailable")?;
    let mut env = vm.attach_current_thread().map_err(|_| "Widget update unavailable")?;
    let activity = unsafe { JObject::from_raw(context.context().cast()) };
    let result = (|| -> jni::errors::Result<()> {
        let loader = env.call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let name = env.new_string("com.courseplanner.desktop.WidgetNavigation")?;
        let class = env.call_method(loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
        env.call_static_method(JClass::from(class), "markScheduleDirty", "(Landroid/content/Context;)V", &[JValue::Object(&activity)])?;
        Ok(())
    })();
    if result.is_err() { let _ = env.exception_clear(); }
    result.map_err(|_| "Widget update unavailable".to_string())
}
#[cfg(not(target_os = "android"))]
pub fn notify_schedule_change() -> Result<(), String> { Ok(()) }

#[cfg(target_os = "android")]
pub fn local_network_available() -> Result<bool, String> {
    use jni::{objects::{JClass, JObject, JValue}, JavaVM};
    let context = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }.map_err(|_| "Network state unavailable")?;
    let mut env = vm.attach_current_thread().map_err(|_| "Network state unavailable")?;
    let activity = unsafe { JObject::from_raw(context.context().cast()) };
    let result = (|| -> jni::errors::Result<bool> {
        let loader = env.call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let name = env.new_string("com.courseplanner.desktop.LanNetwork")?;
        let class = env.call_method(loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
        env.call_static_method(JClass::from(class), "available", "(Landroid/content/Context;)Z", &[JValue::Object(&activity)])?.z()
    })();
    if result.is_err() { let _ = env.exception_clear(); }
    result.map_err(|_| "Network state unavailable".into())
}
