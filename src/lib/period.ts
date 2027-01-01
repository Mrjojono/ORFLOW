/** Periods offered wherever runs or costs are chosen by date. */
export type Period = "all" | "today" | "week" | "days" | "month";

export const PERIODS: { value: Period; label: string }[] = [
  { value: "all", label: "All time" },
  { value: "today", label: "Today" },
  { value: "week", label: "Last 7 days" },
  { value: "days", label: "Last 30 days" },
  { value: "month", label: "This month" },
];

/** When it starts, where the user is. `null`: from the beginning. */
export function startOf(period: Period, now = new Date()): string | null {
  const [year, month, day] = [now.getFullYear(), now.getMonth(), now.getDate()];
  const starts = {
    all: null,
    today: new Date(year, month, day),
    week: new Date(year, month, day - 6),
    days: new Date(year, month, day - 29),
    month: new Date(year, month, 1),
  };
  return starts[period]?.toISOString() ?? null;
}
