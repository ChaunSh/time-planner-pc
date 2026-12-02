import { lazy, StrictMode, Suspense } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { PreferencesProvider } from "./i18n";
import { installM3eFeedback } from "./utils/m3eFeedback";
import "./styles/tokens.css";
import "./styles/global.css";
import "./styles/app.css";

installM3eFeedback();

const App = lazy(() => import("./App"));
const DesktopWidgetPage = lazy(() =>
  import("@platform").then((mod) => ({ default: mod.DesktopWidgetPage })),
);

let isWidget = false;
try {
  isWidget = getCurrentWindow().label === "widget";
} catch {
  isWidget = false;
}
if (isWidget) {
  document.documentElement.classList.add("widget-html");
  document.body.classList.add("widget-body");
}

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <PreferencesProvider>
      <Suspense fallback={null}>
        {isWidget ? <DesktopWidgetPage /> : <App />}
      </Suspense>
    </PreferencesProvider>
  </StrictMode>,
);
