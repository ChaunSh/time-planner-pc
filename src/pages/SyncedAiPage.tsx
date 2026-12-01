import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { usePreferences } from "../i18n";
import type { SyncedAiResult } from "../types";

/** Android only: synchronized structured results, without execution or review controls. */
export function SyncedAiPage() {
  const { language, t } = usePreferences();
  const [items, setItems] = useState<SyncedAiResult[]>([]);
  const [error, setError] = useState(false);
  useEffect(() => {
    let active = true;
    const refresh = () => { void invoke<SyncedAiResult[]>("list_synced_ai_results").then(data => { if (active) { setItems(data); setError(false); } }).catch(() => { if (active) setError(true); }); };
    refresh();
    const unsubscribe = listen("schedule-synced", refresh);
    return () => { active = false; void unsubscribe.then(fn => fn()); };
  }, []);
  return <section className="page-section">
    <p className="section-context">{t("ai.syncedHelp")}</p>
    {error ? <p className="form-error" role="alert">{t("ai.syncedError")}</p> : items.length === 0 ? <p className="rail-muted">{t("ai.syncedEmpty")}</p> :
      <div className="ai-suggestion-grid">{items.map(item => <article className="ai-suggestion-card" key={item.id}>
        <div className="ai-suggestion-head"><strong>{language === "zh" ? item.titleZh : item.titleEn}</strong><span className="status-badge">{t(item.importance === "high" ? "ai.high" : item.importance === "low" ? "ai.low" : "ai.medium")}</span></div>
        {item.startAt && item.endAt && <p>{new Date(item.startAt).toLocaleString()} – {new Date(item.endAt).toLocaleString()}</p>}
        {(language === "zh" ? item.locationZh : item.locationEn) && <p>{language === "zh" ? item.locationZh : item.locationEn}</p>}
        {(language === "zh" ? item.descriptionZh : item.descriptionEn) && <p>{language === "zh" ? item.descriptionZh : item.descriptionEn}</p>}
        <small>{t(item.status === "accepted" ? "ai.statusAccepted" : item.status === "rejected" ? "ai.statusRejected" : item.status === "pending" ? "ai.syncedPending" : "ai.syncedClassification")}</small>
      </article>)}</div>}
  </section>;
}
