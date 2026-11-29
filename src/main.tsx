import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import { WidgetPage } from "./pages/WidgetPage";
import { PreferencesProvider } from "./i18n";
import "./styles/tokens.css";
import "./styles/global.css";
import "./styles/app.css";

let isWidget = false;
try {
  isWidget = getCurrentWindow().label === "widget";
} catch {
  isWidget = false;
}
if (isWidget) {
  document.body.classList.add("widget-body");
}

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <PreferencesProvider>{isWidget ? <WidgetPage /> : <App />}</PreferencesProvider>
  </StrictMode>,
);
