// Windows platform composition.
//
// Vite aliases `@platform` to this file for Windows builds. Android resolves
// `@platform` to `./android.tsx` instead, so none of the Windows-only pages or
// components imported here are reachable from the Android bundle.
import { CanvasFeedCard } from "../components/CanvasFeedCard";
import { DesktopWidgetControls } from "../components/DesktopWidgetControls";
import { MailSettingsCard } from "../components/MailSettingsCard";
import { AiPage } from "../pages/AiPage";
import { AcademicPdfReview } from "../pages/AcademicPdfReview";
import { WidgetPage } from "../pages/WidgetPage";
import type { CanvasFeedSyncResult } from "../types";

export { DesktopWidgetControls };

export function AiWorkspace({ onRefresh }: { onRefresh: () => Promise<void> | void }) {
  return <AiPage onRefresh={onRefresh} />;
}

export function PlatformMailSettings() {
  return <MailSettingsCard />;
}

export function AcademicCalendarImport({ onRefresh }: { onRefresh: () => Promise<void> | void }) {
  return <AcademicPdfReview onRefresh={onRefresh} />;
}

export function PlatformCanvasFeed({ onSynced }: { onSynced: (result: CanvasFeedSyncResult) => void }) {
  return <CanvasFeedCard onSynced={onSynced} />;
}

/** The desktop widget is a separate Windows webview, so no in-page bridge is needed. */
export function PlatformWidgetBridge(_: {
  activeSemesterId: string | null;
  language: "zh" | "en";
  onOpenDate: (date: Date) => void;
}) {
  return null;
}

export function DesktopWidgetPage() {
  return <WidgetPage />;
}
