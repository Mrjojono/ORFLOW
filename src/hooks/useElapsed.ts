import { useEffect, useState } from "react";

/** Seconds since `startIso`, counted while `active`. */
export function useElapsed(startIso: string | null | undefined, active: boolean): number | null {
  const [elapsed, setElapsed] = useState<number | null>(null);
  useEffect(() => {
    if (!active || !startIso) {
      setElapsed(null);
      return;
    }
    const start = new Date(startIso).getTime();
    const tick = () => setElapsed(Math.floor((Date.now() - start) / 1000));
    tick();
    const id = setInterval(tick, 1000);
    return () => clearInterval(id);
  }, [startIso, active]);
  return elapsed;
}
