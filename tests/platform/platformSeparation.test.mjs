// Guards the v0.2 platform separation requirement: Android must not contain
// email account management, Microsoft 365 authentication/IMAP, email storage or
// AI execution code. These tests inspect the build-time composition points.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (path) => readFileSync(join(root, path), "utf8");

test("Android platform module imports no Windows mail, AI or widget code", () => {
  const android = read("src/platform/android.tsx");
  for (const forbidden of [
    "../pages/AiPage",
    "MailSettingsCard",
    "CanvasFeedCard",
    "windowsApi",
    "../pages/WidgetPage",
    "components/DesktopWidgetControls",
    "AcademicPdfReview",
  ]) {
    assert.ok(!android.includes(forbidden), `android platform module must not reference ${forbidden}`);
  }
  assert.ok(android.includes("SyncedAiPage"), "Android must expose read-only synchronized AI results");
});

test("shared frontend API client contains no Windows-only IPC methods", () => {
  const shared = read("src/services/tauri.ts");
  for (const forbidden of [
    "mail_service_call",
    "start_mail_service",
    "get_ai_config",
    "analyze_text",
    "analyze_cached_email",
    "sync_canvas_feed",
    "show_desktop_widget",
    "save_pdf_drafts",
  ]) {
    assert.ok(!shared.includes(forbidden), `shared API client must not expose ${forbidden}`);
  }
});

test("Rust gates Windows-only modules behind cfg(target_os = windows)", () => {
  const modules = read("src-tauri/src/services/mod.rs");
  for (const name of ["ai", "canvas_feed", "mail", "widget"]) {
    const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    assert.match(
      modules,
      new RegExp(`#\\[cfg\\(target_os = "windows"\\)\\]\\s*pub mod ${escaped};`),
      `${name} must be compiled only on Windows`,
    );
  }
  assert.match(
    modules,
    /#\[cfg\(target_os = "windows"\)\]\s*pub mod ai_types;/,
    "PDF review types must be Windows-only",
  );
});

test("Android handler registration lists no mail, AI execution or desktop widget commands", () => {
  const lib = read("src-tauri/src/lib.rs");
  const start = lib.indexOf('#[cfg(target_os = "android")]\n    let builder');
  assert.ok(start >= 0, "Android handler must be conditionally registered");
  const end = lib.indexOf('#[cfg(not(any(target_os = "windows", target_os = "android")))]');
  assert.ok(end > start, "Android handler section must be delimited by cfg blocks");
  const androidHandler = lib.slice(start, end);
  for (const forbidden of [
    "commands::start_mail_service",
    "commands::mail_service_call",
    "commands::analyze_text",
    "commands::analyze_cached_email",
    "commands::get_ai_config",
    "commands::accept_activity_suggestion",
    "commands::show_desktop_widget",
    "commands::sync_canvas_feed",
  ]) {
    assert.ok(!androidHandler.includes(forbidden), `Android handler must not register ${forbidden}`);
  }
  assert.ok(androidHandler.includes("commands::list_synced_ai_results"));
});

test("LAN authority roles are split between Windows and Android handlers", () => {
  const lib = read("src-tauri/src/lib.rs");
  const windowsStart = lib.indexOf('#[cfg(target_os = "windows")]\n    let builder');
  const androidStart = lib.indexOf('#[cfg(target_os = "android")]\n    let builder');
  assert.ok(windowsStart >= 0 && androidStart > windowsStart, "both handler sections must exist");
  const fallbackStart = lib.indexOf('#[cfg(not(any(target_os = "windows", target_os = "android")))]');
  assert.ok(fallbackStart > androidStart, "Android handler must be delimited by the fallback handler");
  const windowsHandler = lib.slice(windowsStart, androidStart);
  const androidHandler = lib.slice(androidStart, fallbackStart);

  for (const required of ["commands::start_lan_server", "commands::refresh_lan_pairing_code"]) {
    assert.ok(windowsHandler.includes(required), `Windows handler must register ${required}`);
  }
  for (const forbidden of ["commands::pair_lan_device", "commands::sync_lan_peer", "commands::discover_lan_peers"]) {
    assert.ok(!windowsHandler.includes(forbidden), `Windows authority must not register client command ${forbidden}`);
  }
  for (const required of ["commands::pair_lan_device", "commands::sync_lan_peer", "commands::discover_lan_peers"]) {
    assert.ok(androidHandler.includes(required), `Android client must register ${required}`);
  }
  for (const forbidden of ["commands::start_lan_server", "commands::stop_lan_server", "commands::lan_server_status", "commands::refresh_lan_pairing_code"]) {
    assert.ok(!androidHandler.includes(forbidden), `Android client must not register server command ${forbidden}`);
  }
});
