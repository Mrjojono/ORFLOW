/**
 * How far to move something so that it is visible between `low` and `high`. If it is too
 * long to fit, its start is what shows.
 */
export function shiftIntoView(start: number, end: number, low: number, high: number, margin = 24): number {
  const toStart = low + margin - start;
  if (toStart > 0) return toStart;
  const toEnd = high - margin - end;
  return toEnd < 0 ? Math.max(toEnd, toStart) : 0;
}
