/** Accept only bounded epoch milliseconds returned by the native widget bridge. */
export function widgetDestination(value: unknown): Date | null {
  if (typeof value !== "number" || !Number.isSafeInteger(value) || value < 0 || value > 4_102_444_800_000) return null;
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? null : date;
}
