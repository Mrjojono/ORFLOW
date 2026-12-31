import { useState } from "react";

interface Limits {
  initial: number;
  min: number;
  max: number;
}

const clamp = (size: number, { min, max }: Limits) => Math.round(Math.min(max, Math.max(min, size)));

/** The size of a panel, kept from one session to the next. */
export function usePanelSize(name: string, limits: Limits) {
  const key = `af-size-${name}`;
  const [size, setSize] = useState(() => {
    const kept = Number(localStorage.getItem(key));
    return clamp(kept || limits.initial, limits);
  });
  const resize = (next: number | null) => {
    const value = clamp(next ?? limits.initial, limits);
    setSize(value);
    localStorage.setItem(key, String(value));
  };
  return { size, resize, ...limits };
}
