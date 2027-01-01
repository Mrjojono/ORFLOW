const durationCache = new Map<string, string>();
const MAX_CACHE_SIZE = 1000;

export function formatDuration(startedAt: string, finishedAt: string): string {
  const key = startedAt + "|" + finishedAt;
  const cached = durationCache.get(key);
  if (cached !== undefined) return cached;
  try {
    const start = new Date(startedAt).getTime();
    const end = new Date(finishedAt).getTime();
    const diffMs = end - start;
    if (diffMs < 0 || isNaN(diffMs)) {
      durationCache.set(key, "");
      return "";
    }
    const result = formatMs(diffMs);
    if (durationCache.size >= MAX_CACHE_SIZE) durationCache.clear();
    durationCache.set(key, result);
    return result;
  } catch {
    durationCache.set(key, "");
    return "";
  }
}

export function clearDurationCache() {
  durationCache.clear();
}

export function formatMs(ms: number): string {
  if (ms < 1000) return `${ms}ms`;
  const secs = ms / 1000;
  if (secs < 60) return `${secs.toFixed(1)}s`;
  const mins = Math.floor(secs / 60);
  const remSecs = Math.round(secs % 60);
  if (mins < 60) return remSecs > 0 ? `${mins}m ${remSecs}s` : `${mins}m`;
  const hours = Math.floor(mins / 60);
  const remMins = mins % 60;
  return remMins > 0 ? `${hours}h ${remMins}m` : `${hours}h`;
}

/** "14:32" today, "31 Dec, 14:32" before. */
export function formatMoment(iso: string, seconds = false): string {
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) return iso;
  const now = new Date();
  const time = at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: seconds ? "2-digit" : undefined });
  if (at.toDateString() === now.toDateString()) return time;
  const year = at.getFullYear() === now.getFullYear() ? undefined : "numeric";
  return `${at.toLocaleDateString([], { day: "numeric", month: "short", year })}, ${time}`;
}

/** "today at 14:32", "tomorrow at 09:00", "Mon 4 Jan at 09:00". */
export function formatNext(iso: string, now = new Date()): string {
  const at = new Date(iso);
  const time = at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  const day = [now, tomorrow].findIndex((d) => d.toDateString() === at.toDateString());
  const name = ["today", "tomorrow"][day] ?? at.toLocaleDateString([], { weekday: "short", day: "numeric", month: "short" });
  return `${name} at ${time}`;
}

export function formatElapsed(startedAt: string): string {
  try {
    const start = new Date(startedAt).getTime();
    const now = Date.now();
    const diffMs = now - start;
    if (diffMs < 0 || isNaN(diffMs)) return "";
    return formatMs(diffMs);
  } catch {
    return "";
  }
}

/** Two decimals, four for less than a cent. */
export function formatCost(cost: number): string {
  return `$${cost.toFixed(cost > 0 && cost < 0.01 ? 4 : 2)}`;
}

export function formatSize(bytes: number): string {
  const units = ["B", "KB", "MB", "GB"];
  let i = 0;
  while (bytes >= 1024 && i < units.length - 1) {
    bytes /= 1024;
    i++;
  }
  return `${bytes < 10 && i > 0 ? bytes.toFixed(1) : Math.round(bytes)} ${units[i]}`;
}

/** "950 tokens", "12.4k tokens". */
export function formatTokens({ input, output }: { input: number; output: number }): string {
  const total = input + output;
  return `${total < 1000 ? total : `${(total / 1000).toFixed(1)}k`} tokens`;
}
