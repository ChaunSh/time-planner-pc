import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { M3DateTimePicker } from "../components/M3DateTimePicker";
import { M3NumberInput } from "../components/M3NumberInput";
import { M3Select } from "../components/M3Select";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { Semester } from "../types";
import { readPdfDrafts, type PdfEntry } from "./pdfDrafts";

type Entry = PdfEntry & { id: string };
type StoredDraft = { id: string; sourceName: string; data: Omit<PdfEntry, "id" | "sourceName"> };
const toStored = ({ id, sourceName, ...data }: Entry): StoredDraft => ({ id, sourceName: sourceName ?? "", data });
const fromStored = ({ id, sourceName, data }: StoredDraft): Entry => ({ id, sourceName, ...data });
const DRAFT_KEY = "courseplanner.academic-pdf.pending.v1";

interface AcademicPdfReviewProps {
  onRefresh: () => Promise<void> | void;
  expanded: boolean;
  onExpandedChange: (expanded: boolean) => void;
  draftSemesterName?: string;
  onEnsureSemester?: () => Promise<Semester>;
}

const DRAFT_SEMESTER = "__draft_semester__";

export function AcademicPdfReview({
  onRefresh,
  expanded,
  onExpandedChange,
  draftSemesterName = "",
  onEnsureSemester,
}: AcademicPdfReviewProps) {
  const { t, language } = usePreferences();
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [file, setFile] = useState<File | null>(null);
  const [semesters, setSemesters] = useState<Semester[]>([]);
  const [semester, setSemester] = useState("");
  const [entries, setEntries] = useState<Entry[]>([]);
  const [loading, setLoading] = useState(true);
  const [boundaryConfirmed, setBoundaryConfirmed] = useState<string | null>(null);
  const [analyzed, setAnalyzed] = useState(false);
  const [cachedHit, setCachedHit] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [analysisError, setAnalysisError] = useState("");
  const [requestTrace, setRequestTrace] = useState("");
  const [responseTrace, setResponseTrace] = useState("");
  const [resultsHost, setResultsHost] = useState<HTMLElement | null>(null);

  const update = (index: number, change: Partial<Entry>) => {
    setBoundaryConfirmed(null);
    setEntries((current) => current.map((entry, i) => (i === index ? { ...entry, ...change } : entry)));
  };

  useEffect(() => {
    void (async () => {
      try {
        const raw = localStorage.getItem(DRAFT_KEY);
        if (raw !== null) {
          const source: unknown = JSON.parse(raw);
          const valid = readPdfDrafts(raw);
          if (!Array.isArray(source) || source.length !== valid.length) {
            throw new Error("Legacy PDF drafts are invalid; original data has been preserved");
          }
          const legacy = valid.map((entry) => ({ ...entry, id: entry.id ?? crypto.randomUUID() }));
          localStorage.setItem(DRAFT_KEY, JSON.stringify(legacy));
          if (legacy.length) await invoke("save_pdf_drafts", { drafts: legacy.map(toStored) });
          localStorage.removeItem(DRAFT_KEY);
        }
        const [dates, terms] = await Promise.all([
          invoke<StoredDraft[]>("list_pdf_drafts"),
          api.listSemesters(),
        ]);
        setEntries(dates.map(fromStored));
        setSemesters(terms);
      } catch (cause) {
        setError(errorMessage(cause));
      } finally {
        setLoading(false);
      }
    })();
  }, []);

  useEffect(() => {
    setResultsHost(expanded ? document.getElementById("academic-pdf-results") : null);
  }, [expanded]);

  useEffect(() => {
    if (!semester && draftSemesterName.trim()) setSemester(DRAFT_SEMESTER);
  }, [draftSemesterName, semester]);

  const chooseFile = () => {
    const input = fileInputRef.current;
    if (!input) return;
    // Reset the native input so choosing the same file again still fires change.
    input.value = "";
    input.click();
  };

  const analyze = async () => {
    if (!file) return;
    setBusy(true);
    setError("");
    setAnalysisError("");
    setRequestTrace("");
    setResponseTrace("");
    setAnalyzed(false);
    setCachedHit(false);
    try {
      if (file.size > 10 * 1024 * 1024) throw new Error(t("ai.pdfTooLarge"));
      const bytes = new Uint8Array(await file.arrayBuffer());
      let binary = "";
      const chunkSize = 0x8000;
      for (let offset = 0; offset < bytes.length; offset += chunkSize) {
        binary += String.fromCharCode(...bytes.subarray(offset, offset + chunkSize));
      }
      const analysis = await invoke<{
        dates: PdfEntry[];
        request: string;
        response: string;
        error?: string | null;
        cached?: boolean;
      }>("analyze_academic_pdf", {
        fileName: file.name,
        fileBase64: btoa(binary),
      });
      setRequestTrace(analysis.request);
      setResponseTrace(analysis.response);
      setAnalysisError(analysis.error ?? "");
      setCachedHit(Boolean(analysis.cached));
      const existingKeys = new Set(
        entries.map((item) => `${item.kind}|${item.startDate}|${item.endDate}|${item.page}|${item.title.zh}|${item.title.en}`),
      );
      const results = analysis.dates.filter(
        (result) =>
          !existingKeys.has(
            `${result.kind}|${result.startDate}|${result.endDate}|${result.page}|${result.title.zh}|${result.title.en}`,
          ),
      );
      if (entries.length + results.length > 100) throw new Error(t("ai.pdfTooMany"));
      const drafts: Entry[] = results.map((result) => ({
        ...result,
        id: crypto.randomUUID(),
        sourceName: file.name.slice(0, 255),
      }));
      if (drafts.length) {
        await invoke("save_pdf_drafts", { drafts: drafts.map(toStored) });
        setEntries((current) => [...current, ...drafts]);
      }
      setAnalyzed(drafts.length > 0 || Boolean(analysis.cached));
      onExpandedChange(true);
    } catch (cause) {
      const message = errorMessage(cause);
      if (message.includes("AI raw output") || message.includes("Cannot read AI provider response")) {
        setAnalysisError(message);
        setError("");
        onExpandedChange(true);
      } else {
        setError(message);
      }
    } finally {
      setBusy(false);
    }
  };

  const save = async (entry: Entry, accept: boolean) => {
    setBusy(true);
    setError("");
    try {
      let targetSemesters = semesters;
      let targetId = semester;
      if (accept && targetId === DRAFT_SEMESTER) {
        if (!draftSemesterName.trim() || !onEnsureSemester) {
          throw new Error(t("ai.pdfSaveSemesterFirst"));
        }
        const created = await onEnsureSemester();
        targetSemesters = [...semesters, created];
        targetId = created.id;
        setSemesters(targetSemesters);
        setSemester(created.id);
      }
      if (accept && (entry.kind === "semester_start" || entry.kind === "semester_end")) {
        const target = targetSemesters.find((item) => item.id === targetId);
        if (!target || boundaryConfirmed !== entry.id) throw new Error(t("ai.pdfBoundaryConfirm"));
        await invoke("apply_pdf_semester_boundary", {
          draft: toStored(entry),
          semesterId: targetId,
          expectedUpdatedAt: target.updatedAt,
        });
        setBoundaryConfirmed(null);
      } else if (accept && entry.kind === "teaching_week") {
        const target = targetSemesters.find((item) => item.id === targetId);
        if (!target || boundaryConfirmed !== entry.id) throw new Error(t("ai.pdfWeekConfirm"));
        await invoke("apply_pdf_teaching_week", {
          draft: toStored(entry),
          semesterId: targetId,
          expectedUpdatedAt: target.updatedAt,
          language,
        });
        setBoundaryConfirmed(null);
      } else {
        await invoke("review_pdf_draft", { draft: toStored(entry), semesterId: accept ? targetId : null, language });
      }
      setEntries((current) => current.filter((item) => item.id !== entry.id));
      if (accept) {
        setSemesters(await api.listSemesters());
        await onRefresh();
      }
    } catch (cause) {
      setError(errorMessage(cause));
      setBoundaryConfirmed(null);
      void api.listSemesters().then(setSemesters).catch(() => {});
    } finally {
      setBusy(false);
    }
  };

  const results = (
    <div className="academic-pdf-results">
      {cachedHit && (
        <p className="course-notice" role="status">
          {t("ai.pdfCachedNotice")}
        </p>
      )}
      {requestTrace && (
        <section className="academic-pdf-trace">
          <h3>{t("ai.requestTrace")}</h3>
          <pre className="academic-pdf-raw-output">{requestTrace}</pre>
        </section>
      )}
      {(responseTrace || requestTrace) && (
        <section className="academic-pdf-trace">
          <h3>{t("ai.responseTrace")}</h3>
          <pre className="academic-pdf-raw-output">
            {responseTrace || t("ai.emptyResponse")}
          </pre>
        </section>
      )}
      {analysisError && <pre className="academic-pdf-raw-output">{analysisError}</pre>}
      <p>{t("ai.pdfReview")}</p>
      <label className="field">
        <span>{t("ai.pdfSemester")}</span>
        <M3Select
          value={semester}
          aria-label={t("ai.pdfSemester")}
          onChange={(next) => {
            setSemester(next);
            setBoundaryConfirmed(null);
          }}
          options={[
            { value: "", label: "—" },
            ...(draftSemesterName.trim() && !semesters.some((item) => item.name === draftSemesterName.trim())
              ? [{ value: DRAFT_SEMESTER, label: `${draftSemesterName.trim()} · ${t("ai.pdfDraftSemester")}` }]
              : []),
            ...semesters.map((item) => ({ value: item.id, label: item.name })),
          ]}
        />
      </label>
      <div className="academic-pdf-result-list">
        {entries.map((entry, index) => (
          <article className="ai-suggestion-card" key={entry.id}>
            <p>{entry.sourceName} · {t("ai.pdfPage")} {entry.page}</p>
            <label className="field">
              <span>{t("ai.pdfKind")}</span>
              <M3Select
                value={entry.kind}
                aria-label={t("ai.pdfKind")}
                onChange={(next) => update(index, { kind: next })}
                options={[
                  { value: "semester_start", label: t("ai.pdfSemesterStart") },
                  { value: "semester_end", label: t("ai.pdfSemesterEnd") },
                  { value: "teaching_week", label: t("ai.pdfTeachingWeek") },
                  { value: "holiday", label: t("ai.pdfHoliday") },
                  { value: "special_teaching", label: t("ai.pdfSpecialTeaching") },
                  { value: "exam", label: t("ai.pdfExam") },
                  { value: "academic", label: t("ai.pdfAcademic") },
                ]}
              />
            </label>
            <label className="field">
              <span>{t("ai.pdfStart")}</span>
              <M3DateTimePicker mode="date" value={entry.startDate} onChange={(next) => update(index, { startDate: next })} aria-label={t("ai.pdfStart")} />
            </label>
            <label className="field">
              <span>{t("ai.pdfEnd")}</span>
              <M3DateTimePicker mode="date" value={entry.endDate} onChange={(next) => update(index, { endDate: next })} aria-label={t("ai.pdfEnd")} />
            </label>
            {(["zh", "en"] as const).map((lang) => (
              <label className="field" key={lang}>
                <span>{t("ai.pdfName")} ({lang})</span>
                <input
                  value={entry.title[lang]}
                  maxLength={200}
                  onChange={(event) => update(index, { title: { ...entry.title, [lang]: event.target.value } })}
                />
              </label>
            ))}
            <p>{entry.description[language]}</p>
            {entry.kind === "special_teaching" && (
              <label className="field">
                <span>{t("ai.pdfWeekday")}</span>
                <M3Select
                  value={entry.weekday ? String(entry.weekday) : ""}
                  aria-label={t("ai.pdfWeekday")}
                  onChange={(next) => update(index, { weekday: next ? Number(next) : null })}
                  options={[
                    { value: "", label: "—" },
                    ...[1, 2, 3, 4, 5, 6, 7].map((weekday) => {
                      const date = new Date(2026, 8, 6 + weekday);
                      return {
                        value: String(weekday),
                        label: new Intl.DateTimeFormat(language === "zh" ? "zh-CN" : "en-US", { weekday: "long" }).format(date),
                      };
                    }),
                  ]}
                />
              </label>
            )}
            {entry.kind === "teaching_week" && (
              <div>
                <label className="field">
                  <span>{t("ai.pdfWeekNumber")}</span>
                  <M3NumberInput
                    min={1}
                    max={60}
                    value={entry.weekNumber ?? ""}
                    onValueChange={(next) => update(index, { weekNumber: next ? Number(next) : null })}
                  />
                </label>
                <p>{t("ai.pdfWeekImpact")}</p>
                <label>
                  <input
                    type="checkbox"
                    checked={boundaryConfirmed === entry.id}
                    onChange={(event) => setBoundaryConfirmed(event.target.checked ? entry.id : null)}
                  />{" "}
                  {t("ai.pdfWeekConfirm")}
                </label>
              </div>
            )}
            {(entry.kind === "semester_start" || entry.kind === "semester_end") && semester && (
              <div>
                <p>
                  {t("ai.pdfBoundaryCompare", {
                    current: entry.kind === "semester_start"
                      ? semesters.find((item) => item.id === semester)?.startDate ?? ""
                      : semesters.find((item) => item.id === semester)?.endDate ?? "",
                    proposed: entry.startDate,
                  })}
                </p>
                <p>{t("ai.pdfBoundaryImpact")}</p>
                <label>
                  <input
                    type="checkbox"
                    checked={boundaryConfirmed === entry.id}
                    onChange={(event) => setBoundaryConfirmed(event.target.checked ? entry.id : null)}
                  />{" "}
                  {t("ai.pdfBoundaryConfirm")}
                </label>
              </div>
            )}
            <button
              type="button"
              className="btn btn--tonal btn--compact"
              disabled={
                !semester ||
                busy ||
                !entry.startDate ||
                !entry.endDate ||
                entry.endDate < entry.startDate ||
                !entry.title.zh.trim() ||
                !entry.title.en.trim() ||
                ((entry.kind === "semester_start" || entry.kind === "semester_end") &&
                  (boundaryConfirmed !== entry.id || entry.startDate !== entry.endDate)) ||
                (entry.kind === "teaching_week" &&
                  (boundaryConfirmed !== entry.id ||
                    !Number.isInteger(entry.weekNumber) ||
                    (entry.weekNumber ?? 0) < 1 ||
                    (entry.weekNumber ?? 0) > 60))
              }
              onClick={() => void save(entry, true)}
            >
              {t("ai.pdfImport")}
            </button>
            <button type="button" className="btn btn--text btn--compact" disabled={busy} onClick={() => void save(entry, false)}>
              {t("ai.reject")}
            </button>
          </article>
        ))}
      </div>
    </div>
  );

  return (
    <>
      <div className="ai-analyze-card academic-pdf-import">
        <h3>{t("ai.pdfTitle")}</h3>
        <p>{t("ai.pdfHelp")}</p>
        <input
          ref={fileInputRef}
          className="academic-pdf-input"
          type="file"
          accept="application/pdf,.pdf"
          onChange={(event) => {
            setFile(event.target.files?.[0] ?? null);
            setAnalyzed(false);
            setAnalysisError("");
            setRequestTrace("");
            setResponseTrace("");
            onExpandedChange(false);
          }}
        />
        <div className="academic-pdf-actions">
          <button
            type="button"
            className="btn btn--tonal academic-pdf-file"
            onClick={chooseFile}
            title={file?.name ?? t("ai.pdfChooseFile")}
          >
            <span>{file?.name ?? t("ai.pdfChooseFile")}</span>
          </button>
          <button
            type="button"
            className="btn btn--filled academic-pdf-analyze"
            disabled={!file || busy || loading}
            onClick={() => void analyze()}
          >
            {t("ai.pdfAnalyze")}
          </button>
        </div>
        {analyzed && entries.length === 0 && <p>{t("ai.pdfNoResults")}</p>}
        {error && <p className="form-error" role="alert">{error}</p>}
      </div>
      {expanded && resultsHost ? createPortal(results, resultsHost) : null}
    </>
  );
}
