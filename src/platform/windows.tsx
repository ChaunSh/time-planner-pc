// Windows platform composition.
//
// Vite aliases `@platform` to this file for Windows builds. Android resolves
// `@platform` to `./android.tsx` instead, so none of the Windows-only pages or
// components imported here are reachable from the Android bundle.
import { lazy, Suspense } from "react";
import { DesktopWidgetControls } from "../components/DesktopWidgetControls";
import { winApi } from "../services/windowsApi";
import type { CanvasFeedSyncResult, DynamicPalette, PageId, Semester } from "../types";

const LazyCanvasFeedCard = lazy(() =>
  import("../components/CanvasFeedCard").then((mod) => ({ default: mod.CanvasFeedCard })),
);
const LazyMailSettingsCard = lazy(() =>
  import("../components/MailSettingsCard").then((mod) => ({ default: mod.MailSettingsCard })),
);
const LazyAiSettingsCard = lazy(() =>
  import("../components/AiSettingsCard").then((mod) => ({ default: mod.AiSettingsCard })),
);
const LazyWidgetSettingsCard = lazy(() =>
  import("../components/WidgetSettingsCard").then((mod) => ({ default: mod.WidgetSettingsCard })),
);
const LazyAppAutostartCard = lazy(() =>
  import("../components/AppAutostartCard").then((mod) => ({ default: mod.AppAutostartCard })),
);
const LazyAiPage = lazy(() =>
  import("../pages/AiPage").then((mod) => ({ default: mod.AiPage })),
);
const LazyAcademicPdfReview = lazy(() =>
  import("../pages/AcademicPdfReview").then((mod) => ({ default: mod.AcademicPdfReview })),
);
const LazyWidgetPage = lazy(() =>
  import("../pages/WidgetPage").then((mod) => ({ default: mod.WidgetPage })),
);

export { DesktopWidgetControls };
export { WidgetTodoPinButton as PlatformWidgetTodoPin } from "../components/WidgetTodoPinButton";
export const platformOpenExternalUrl = (url: string) => winApi.openExternalUrl(url);
export const platformLoadDynamicPalette = (): Promise<DynamicPalette | null> =>
  Promise.resolve(null);
export const platformSyncSystemBars = (_surfaceHex: string, _isDark: boolean): Promise<void> =>
  Promise.resolve();
export const platformScanPairingQr = (): Promise<string | null> =>
  Promise.resolve(null);

export function AiWorkspace({
  onRefresh,
  onOpenSettings,
}: {
  onRefresh: () => Promise<void> | void;
  onOpenSettings?: () => void;
}) {
  return (
    <Suspense fallback={null}>
      <LazyAiPage onRefresh={onRefresh} onOpenSettings={onOpenSettings} />
    </Suspense>
  );
}

export { TitleBar as PlatformTitleBar } from "../components/TitleBar";

export function PlatformMailSettings() {
  return (
    <Suspense fallback={null}>
      <LazyMailSettingsCard />
    </Suspense>
  );
}

export function PlatformAiSettings() {
  return (
    <Suspense fallback={null}>
      <LazyAiSettingsCard />
    </Suspense>
  );
}

export function PlatformWidgetSettings() {
  return (
    <Suspense fallback={null}>
      <LazyWidgetSettingsCard />
    </Suspense>
  );
}

export function PlatformAppAutostart() {
  return (
    <Suspense fallback={null}>
      <LazyAppAutostartCard />
    </Suspense>
  );
}

export function AcademicCalendarImport({
  onRefresh,
  expanded,
  onExpandedChange,
  draftSemesterName,
  onEnsureSemester,
}: {
  onRefresh: () => Promise<void> | void;
  expanded: boolean;
  onExpandedChange: (expanded: boolean) => void;
  draftSemesterName?: string;
  onEnsureSemester?: () => Promise<Semester>;
}) {
  return (
    <Suspense fallback={null}>
      <LazyAcademicPdfReview
        onRefresh={onRefresh}
        expanded={expanded}
        onExpandedChange={onExpandedChange}
        draftSemesterName={draftSemesterName}
        onEnsureSemester={onEnsureSemester}
      />
    </Suspense>
  );
}

export function PlatformCanvasFeed({ onSynced }: { onSynced: (result: CanvasFeedSyncResult) => void }) {
  return (
    <Suspense fallback={null}>
      <LazyCanvasFeedCard onSynced={onSynced} />
    </Suspense>
  );
}

/** The desktop widget is a separate Windows webview, so no in-page bridge is needed. */
export function PlatformWidgetBridge(_: {
  activeSemesterId: string | null;
  language: "zh" | "en";
  onOpenDate: (date: Date) => void;
  onOpenPage?: (page: PageId) => void;
}) {
  return null;
}

export function DesktopWidgetPage() {
  return (
    <Suspense fallback={null}>
      <LazyWidgetPage />
    </Suspense>
  );
}
