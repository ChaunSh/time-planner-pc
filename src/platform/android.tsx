// Android platform composition.
//
// This module deliberately contains no email, AI execution, academic PDF
// review, or Windows desktop-widget imports. Vite aliases `@platform` here for
// Android builds, keeping Windows-only code out of the APK bundle.
import { lazy, Suspense, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { SyncedAiPage } from "../pages/SyncedAiPage";
import { updateAndroidWidget } from "../widget/android";
import { widgetDestination } from "../widget/navigation";
import type { CanvasFeedSyncResult, DynamicPalette, PageId } from "../types";

const LazyCanvasFeedCard = lazy(() =>
  import("../components/CanvasFeedCard").then((mod) => ({ default: mod.CanvasFeedCard })),
);
const LazyAndroidWidgetSettingsCard = lazy(() =>
  import("../components/AndroidWidgetSettingsCard").then((mod) => ({
    default: mod.AndroidWidgetSettingsCard,
  })),
);

export { AndroidWidgetTodoPinButton as PlatformWidgetTodoPin } from "../components/AndroidWidgetTodoPinButton";

export const platformOpenExternalUrl = (url: string) =>
  invoke<void>("open_external_url", { url });

export const platformLoadDynamicPalette = (): Promise<DynamicPalette | null> =>
  invoke<DynamicPalette | null>("get_android_dynamic_palette").catch(() => null);

export const platformSyncSystemBars = (surfaceHex: string, isDark: boolean): Promise<void> =>
  invoke<void>("set_android_system_bars", { surfaceHex, isDark }).catch(() => undefined);

export const platformScanPairingQr = (): Promise<string | null> =>
  invoke<string | null>("scan_lan_pairing_qr");

export function AiWorkspace({
  onRefresh,
  onOpenSettings,
}: {
  onRefresh: () => Promise<void> | void;
  onOpenSettings?: () => void;
}) {
  void onRefresh;
  void onOpenSettings;
  return <SyncedAiPage />;
}

export function PlatformTitleBar(_: { semesterName?: string | null }) {
  return null;
}

export function PlatformMailSettings() {
  return null;
}

export function PlatformAiSettings() {
  return null;
}

export function PlatformAppAutostart() {
  return null;
}

export function PlatformWidgetSettings() {
  return (
    <Suspense fallback={null}>
      <LazyAndroidWidgetSettingsCard />
    </Suspense>
  );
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

export function PlatformCanvasFeed({ onSynced }: { onSynced: (result: CanvasFeedSyncResult) => void }) {
  return (
    <Suspense fallback={null}>
      <LazyCanvasFeedCard onSynced={onSynced} />
    </Suspense>
  );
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
  onOpenPage,
}: {
  activeSemesterId: string | null;
  language: "zh" | "en";
  onOpenDate: (date: Date) => void;
  onOpenPage?: (page: PageId) => void;
}) {
  const openDate = useRef(onOpenDate);
  openDate.current = onOpenDate;
  const openPage = useRef(onOpenPage);
  openPage.current = onOpenPage;

  useEffect(() => {
    let active = true;
    let running = false;
    const poll = async () => {
      if (running) return;
      running = true;
      try {
        const [rawDate, page] = await Promise.all([
          invoke<number | null>("take_android_widget_destination").catch(() => null),
          invoke<PageId | null>("take_android_widget_page").catch(() => null),
        ]);
        const date = widgetDestination(rawDate);
        if (active && date) {
          openDate.current(date);
        } else if (active && page && openPage.current) {
          openPage.current(page);
        }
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
      void updateAndroidWidget(locale, false).catch(() => {
        // The widget snapshot is best-effort; a missing active semester is valid.
      });
    };
    update();
    const stops: Array<() => void> = [];
    let disposed = false;
    for (const eventName of [
      "schedule-synced",
      "workspace-data-updated",
      "canvas-feed-synced",
      "android-widget-config-updated",
    ]) {
      void listen(eventName, update)
        .then((stop) => {
          if (disposed) stop();
          else stops.push(stop);
        })
        .catch(() => {});
    }
    const onThemeChange = () => update();
    window.addEventListener("cp:theme-updated", onThemeChange);
    const refreshOnResume = () => {
      if (document.visibilityState === "visible") update();
    };
    document.addEventListener("visibilitychange", refreshOnResume);
    const timer = setInterval(update, 5 * 60 * 1000);
    return () => {
      disposed = true;
      for (const stop of stops) stop();
      window.removeEventListener("cp:theme-updated", onThemeChange);
      document.removeEventListener("visibilitychange", refreshOnResume);
      clearInterval(timer);
    };
  }, [activeSemesterId, language]);

  return null;
}
