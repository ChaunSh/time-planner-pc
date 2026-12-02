//! Platform modules.
//!
//! The AI engine and its PDF review types, Microsoft 365 mail, and the Windows
//! desktop widget are Windows-only and must not be compiled into the Android
//! application. Canvas Calendar Feed uses Windows Credential Manager on Windows
//! and Android Keystore AES-GCM on Android. Synced structured AI results use
//! the shared `models` types and remain readable on Android.

#[cfg(target_os = "windows")]
pub mod ai;
#[cfg(target_os = "windows")]
pub mod ai_types;
pub mod android_widget;
pub mod canvas;
#[cfg(any(target_os = "windows", target_os = "android"))]
pub mod canvas_feed;
pub mod lan;
#[cfg(target_os = "windows")]
pub mod mail;
#[cfg(target_os = "windows")]
pub mod single_instance;
pub mod notifications;
pub mod secure_store;
pub mod sis;
#[cfg(target_os = "windows")]
pub mod widget;
