export type PdfEntry = { id?: string; kind: string; startDate: string; endDate: string; page: number;
  weekNumber?: number | null;
  weekday?: number | null;
  sourceName?: string;
  title: { zh: string; en: string }; description: { zh: string; en: string } };

// Persist structured suggestions only; never retain document bytes or extracted text.
export function readPdfDrafts(value: string | null): PdfEntry[] {
  try {
    const parsed: unknown = JSON.parse(value ?? "[]");
    if (!Array.isArray(parsed) || parsed.length > 100) return [];
    return parsed.filter((item): item is PdfEntry => item && typeof item === "object"
      && ["semester_start", "semester_end", "teaching_week", "holiday", "special_teaching", "exam", "academic"].includes(item.kind)
      && typeof item.startDate === "string" && /^\d{4}-\d{2}-\d{2}$/.test(item.startDate)
      && typeof item.endDate === "string" && /^\d{4}-\d{2}-\d{2}$/.test(item.endDate)
      && Number.isInteger(item.page) && item.page > 0 && item.page <= 50
      && (item.weekday === undefined || item.weekday === null || (Number.isInteger(item.weekday) && item.weekday >= 1 && item.weekday <= 7))
      && (item.id === undefined || (typeof item.id === "string" && item.id.length > 0 && item.id.length <= 100))
      && (item.sourceName === undefined || (typeof item.sourceName === "string" && item.sourceName.length <= 255))
      && [item.title, item.description].every((text: unknown) => !!text && typeof text === "object"
        && typeof (text as {zh: unknown}).zh === "string" && typeof (text as {en: unknown}).en === "string"));
  } catch { return []; }
}
