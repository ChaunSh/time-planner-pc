/** Explicit, inclusive ranges override only the dates they cover. */
export function effectiveTeachingWeek(semesterStart: Date, date: Date, ranges: Array<{startDate: string; endDate: string; teachingWeek?: number | null}>): number {
  const day = `${date.getFullYear()}-${`${date.getMonth() + 1}`.padStart(2, "0")}-${`${date.getDate()}`.padStart(2, "0")}`;
  const explicit = ranges.find(item => item.teachingWeek != null && item.startDate <= day && day <= item.endDate);
  if (explicit?.teachingWeek != null) return explicit.teachingWeek;
  const start = Date.UTC(semesterStart.getFullYear(), semesterStart.getMonth(), semesterStart.getDate());
  const current = Date.UTC(date.getFullYear(), date.getMonth(), date.getDate());
  return Math.floor((current - start) / 86_400_000 / 7) + 1;
}
