import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { Semester } from "../types";
import { readPdfDrafts, type PdfEntry } from "./pdfDrafts";

type Entry = PdfEntry & { id: string };
type StoredDraft = { id: string; sourceName: string; data: Omit<PdfEntry, "id" | "sourceName"> };
const toStored = ({ id, sourceName, ...data }: Entry): StoredDraft => ({ id, sourceName: sourceName ?? "", data });
const fromStored = ({ id, sourceName, data }: StoredDraft): Entry => ({ id, sourceName, ...data });
const DRAFT_KEY = "courseplanner.academic-pdf.pending.v1";

export function AcademicPdfReview({ onRefresh }: { onRefresh: () => Promise<void> | void }) {
  const { t, language } = usePreferences();
  const [file, setFile] = useState<File | null>(null);
  const [semesters, setSemesters] = useState<Semester[]>([]);
  const [semester, setSemester] = useState("");
  const [entries, setEntries] = useState<Entry[]>([]);
  const [loading, setLoading] = useState(true);
  const [boundaryConfirmed, setBoundaryConfirmed] = useState<string | null>(null);
  const [analyzed, setAnalyzed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const update = (index: number, change: Partial<Entry>) => { setBoundaryConfirmed(null); setEntries(current => current.map((e, i) => i === index ? { ...e, ...change } : e)); };
  useEffect(() => {
    void (async () => {
      try {
        const raw = localStorage.getItem(DRAFT_KEY);
        if (raw !== null) {
          const source: unknown = JSON.parse(raw);
          const valid = readPdfDrafts(raw);
          if (!Array.isArray(source) || source.length !== valid.length) throw new Error("Legacy PDF drafts are invalid; original data has been preserved");
          const legacy = valid.map(e => ({ ...e, id: e.id ?? crypto.randomUUID() }));
          // Save generated IDs before the database write, so an interrupted migration is repeatable.
          localStorage.setItem(DRAFT_KEY, JSON.stringify(legacy));
          if (legacy.length) await invoke("save_pdf_drafts", { drafts: legacy.map(toStored) });
          localStorage.removeItem(DRAFT_KEY);
        }
        const [dates, terms] = await Promise.all([invoke<StoredDraft[]>("list_pdf_drafts"), api.listSemesters()]);
        setEntries(dates.map(fromStored)); setSemesters(terms);
      } catch (e) { setError(errorMessage(e)); } finally { setLoading(false); }
    })();
  }, []);
  const analyze = async () => {
    if (!file) return;
    setBusy(true); setError(""); setAnalyzed(false);
    try {
      if (file.size > 10 * 1024 * 1024) throw new Error(t("ai.pdfTooLarge"));
      const [{ getDocument, GlobalWorkerOptions }, { default: workerUrl }] = await Promise.all([
        import("pdfjs-dist"), import("pdfjs-dist/build/pdf.worker.min.mjs?url"),
      ]);
      GlobalWorkerOptions.workerSrc = workerUrl;
      const task = getDocument({ data: await file.arrayBuffer(), enableXfa: false });
      const doc = await task.promise;
      try {
        if (doc.numPages > 50) throw new Error(t("ai.pdfTooLarge"));
        const pages: string[] = [];
        let textBytes = 0;
        for (let n = 1; n <= doc.numPages; n++) {
          const page = await doc.getPage(n);
          const content = await page.getTextContent();
          const pageText = content.items.map((item) => "str" in item ? item.str : "").join(" ");
          textBytes += new TextEncoder().encode(pageText).length;
          if (textBytes > 100_000) throw new Error(t("ai.pdfTextTooLarge"));
          pages.push(pageText);
        }
        const results = await invoke<PdfEntry[]>("analyze_academic_pdf", { pages });
        if (entries.length + results.length > 100) throw new Error(t("ai.pdfTooMany"));
        const drafts: Entry[] = results.map(result => ({ ...result, id: crypto.randomUUID(), sourceName: file.name.slice(0, 255) }));
        await invoke("save_pdf_drafts", { drafts: drafts.map(toStored) });
        setEntries(current => [...current, ...drafts]); setAnalyzed(true);
      } finally { await task.destroy(); }
    } catch (e) { setError(errorMessage(e)); } finally { setBusy(false); }
  };
  const save = async (entry: Entry, accept: boolean) => {
    setBusy(true); setError("");
    try {
      if (accept && (entry.kind === "semester_start" || entry.kind === "semester_end")) {
        const target = semesters.find(s => s.id === semester);
        if (!target || boundaryConfirmed !== entry.id) throw new Error(t("ai.pdfBoundaryConfirm"));
        await invoke("apply_pdf_semester_boundary", { draft: toStored(entry), semesterId: semester, expectedUpdatedAt: target.updatedAt });
        setBoundaryConfirmed(null);
      } else if (accept && entry.kind === "teaching_week") {
        const target = semesters.find(s => s.id === semester);
        if (!target || boundaryConfirmed !== entry.id) throw new Error(t("ai.pdfWeekConfirm"));
        await invoke("apply_pdf_teaching_week", { draft: toStored(entry), semesterId: semester, expectedUpdatedAt: target.updatedAt, language });
        setBoundaryConfirmed(null);
      } else {
        await invoke("review_pdf_draft", { draft: toStored(entry), semesterId: accept ? semester : null, language });
      }
      setEntries(current => current.filter(item => item.id !== entry.id));
      if (accept) { setSemesters(await api.listSemesters()); await onRefresh(); }
    } catch (e) { setError(errorMessage(e)); setBoundaryConfirmed(null); void api.listSemesters().then(setSemesters).catch(() => {}); } finally { setBusy(false); }
  };
  return <div className="ai-analyze-card">
    <h3>{t("ai.pdfTitle")}</h3><p>{t("ai.pdfHelp")}</p>
    <input type="file" accept="application/pdf,.pdf" onChange={(e) => { setFile(e.target.files?.[0] ?? null); setAnalyzed(false); }} />
    <button type="button" className="btn btn--filled" disabled={!file || busy || loading} onClick={() => void analyze()}>{t("ai.pdfAnalyze")}</button>
    {analyzed && entries.length === 0 && <p>{t("ai.pdfNoResults")}</p>}
    {entries.length > 0 && <>
      <p>{t("ai.pdfReview")}</p>
      <label className="field"><span>{t("ai.pdfSemester")}</span><select value={semester} onChange={(e) => { setSemester(e.target.value); setBoundaryConfirmed(null); }}><option value="">—</option>{semesters.map(s => <option key={s.id} value={s.id}>{s.name}</option>)}</select></label>
      {entries.map((entry, index) => <article className="ai-suggestion-card" key={entry.id}>
        <p>{entry.sourceName} · {t("ai.pdfPage")} {entry.page}</p>
        <label className="field"><span>{t("ai.pdfKind")}</span><select value={entry.kind} onChange={e => update(index, {kind: e.target.value})}>
          <option value="semester_start">{t("ai.pdfSemesterStart")}</option><option value="semester_end">{t("ai.pdfSemesterEnd")}</option><option value="teaching_week">{t("ai.pdfTeachingWeek")}</option><option value="holiday">{t("ai.pdfHoliday")}</option><option value="special_teaching">{t("ai.pdfSpecialTeaching")}</option><option value="exam">{t("ai.pdfExam")}</option><option value="academic">{t("ai.pdfAcademic")}</option>
        </select></label>
        <label className="field"><span>{t("ai.pdfStart")}</span><input type="date" value={entry.startDate} onChange={e => update(index, {startDate: e.target.value})} /></label>
        <label className="field"><span>{t("ai.pdfEnd")}</span><input type="date" value={entry.endDate} onChange={e => update(index, {endDate: e.target.value})} /></label>
        {(["zh", "en"] as const).map(lang => <label className="field" key={lang}><span>{t("ai.pdfName")} ({lang})</span><input value={entry.title[lang]} maxLength={200} onChange={e => update(index, {title: {...entry.title, [lang]: e.target.value}})} /></label>)}
        <p>{entry.description[language]}</p>
        {entry.kind === "teaching_week" && <div>
          <label className="field"><span>{t("ai.pdfWeekNumber")}</span><input type="number" min="1" max="60" value={entry.weekNumber ?? ""} onChange={e => update(index, {weekNumber: e.target.value ? Number(e.target.value) : null})} /></label>
          <p>{t("ai.pdfWeekImpact")}</p>
          <label><input type="checkbox" checked={boundaryConfirmed === entry.id} onChange={e => setBoundaryConfirmed(e.target.checked ? entry.id : null)} /> {t("ai.pdfWeekConfirm")}</label>
        </div>}
        {(entry.kind === "semester_start" || entry.kind === "semester_end") && semester && <div>
          <p>{t("ai.pdfBoundaryCompare", { current: entry.kind === "semester_start" ? semesters.find(s => s.id === semester)?.startDate ?? "" : semesters.find(s => s.id === semester)?.endDate ?? "", proposed: entry.startDate })}</p>
          <p>{t("ai.pdfBoundaryImpact")}</p>
          <label><input type="checkbox" checked={boundaryConfirmed === entry.id} onChange={e => setBoundaryConfirmed(e.target.checked ? entry.id : null)} /> {t("ai.pdfBoundaryConfirm")}</label>
        </div>}
        <button type="button" className="btn btn--tonal btn--compact" disabled={!semester || busy || !entry.startDate || !entry.endDate || entry.endDate < entry.startDate || !entry.title.zh.trim() || !entry.title.en.trim() || ((entry.kind === "semester_start" || entry.kind === "semester_end") && (boundaryConfirmed !== entry.id || entry.startDate !== entry.endDate)) || (entry.kind === "teaching_week" && (boundaryConfirmed !== entry.id || !Number.isInteger(entry.weekNumber) || (entry.weekNumber ?? 0) < 1 || (entry.weekNumber ?? 0) > 60))} onClick={() => void save(entry, true)}>{t("ai.pdfImport")}</button>
        <button type="button" className="btn btn--text btn--compact" disabled={busy} onClick={() => void save(entry, false)}>{t("ai.reject")}</button>
      </article>)}
    </>}
    {error && <p className="form-error" role="alert">{error}</p>}
  </div>;
}
