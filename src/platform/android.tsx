// Android platform composition.
//
// This module deliberately contains no email, AI execution, Canvas feed
// credential or desktop-widget imports. Vite aliases `@platform` here for
// Android builds, keeping Windows-only code out of the APK bundle.
import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { SyncedAiPage } from "../pages/SyncedAiPage";
import { updateAndroidWidget } from "../widget/android";
import { widgetDestination } from "../widget/navigation";
import type { CanvasFeedSyncResult } from "../types";

export function AiWorkspace({ onRefresh }: { onRefresh: () => Promise<void> | void }) {
  void onRefresh;
  return <SyncedAiPage />;
}

export function PlatformTitleBar(_: { semesterName?: string | null }) {
  return null;
}

export function PlatformMailSettings() {
  return null;
}

export function AcademicCalendarImport(_: {
  onRefresh: () => Promise<void> | void;
  expanded: boolean;
  onExpandedChange: (expanded: boolean) => void;
  draftSemesterName?: string;
  onEnsureSemester?: () => Promise<import("../types").Semester>;
}) {
  return null;
}

export function PlatformCanvasFeed(_: { onSynced: (result: CanvasFeedSyncResult) => void }) {
  return null;
}

export function DesktopWidgetControls() {
  return null;
}

export function DesktopWidgetPage() {
  return null;
}

export function PlatformWidgetBridge({
  activeSemesterId,
  language,
  onOpenDate,
}: {
  activeSemesterId: string | null;
  language: "zh" | "en";
  onOpenDate: (date: Date) => void;
}) {
  const openDate = useRef(onOpenDate);
  openDate.current = onOpenDate;

  useEffect(() => {
    let active = true;
    let running = false;
    const poll = async () => {
      if (running) return;
      running = true;
      try {
        const date = widgetDestination(await invoke<number | null>("take_android_widget_destination"));
        if (active && date) openDate.current(date);
      } catch {
        // Retry when the native bridge becomes available.
      } finally {
        running = false;
      }
    };
    void poll();
    const timer = setInterval(() => void poll(), 1000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    const locale = language === "zh" ? "zh-CN" : "en-US";
    const update = () => {
      void updateAndroidWidget(locale).catch(() => {
        // The widget snapshot is best-effort; a missing active semester is valid.
      });
    };
    update();
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listen("schedule-synced", update)
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {});
    const refreshOnResume = () => {
      if (document.visibilityState === "visible") update();
    };
    document.addEventListener("visibilitychange", refreshOnResume);
    const timer = setInterval(update, 5 * 60 * 1000);
    return () => {
      disposed = true;
      unlisten?.();
      document.removeEventListener("visibilitychange", refreshOnResume);
      clearInterval(timer);
    };
  }, [activeSemesterId, language]);

  return null;
}
