//! Platform modules.
//!
//! The AI engine and its PDF review types, Microsoft 365 mail, Canvas feed
//! credential management and the desktop widget are Windows-only and must not
//! be compiled into the Android application. Synced structured AI results use
//! the shared `models` types and remain readable on Android.

#[cfg(target_os = "windows")]
pub mod ai;
#[cfg(target_os = "windows")]
pub mod ai_types;
pub mod android_widget;
pub mod canvas;
#[cfg(target_os = "windows")]
pub mod canvas_feed;
pub mod lan;
#[cfg(target_os = "windows")]
pub mod mail;
pub mod secure_store;
pub mod sis;
#[cfg(target_os = "windows")]
pub mod widget;
