import { useLayoutEffect, useRef } from "react";

/** The user pauses: what they typed is applied. */
const PAUSE = 400;

import { sameContent } from "../lib/pipelineDiff";
import { flushDraft, setDraft } from "../stores/pipelineStore";

/**
 * Declare what a side panel holds. Whatever the user changed since the panel was
 * filled is applied after a short pause, and by the store before any action that would
 * drop or ignore it: save, run, undo, select something else, close the panel…
 *
 * `source` is the object the fields were filled from, undefined until they are.
 * Only modified fields are passed to `apply`: the others keep the file's value.
 */
export function useDraft<T extends object>(
  source: unknown,
  values: T | null,
  apply: (changes: Partial<T>) => void,
) {
  const filled = useRef<{ source: unknown; values: T } | null>(null);

  useLayoutEffect(() => {
    if (!source || !values) return setDraft(null);
    if (filled.current?.source !== source) filled.current = { source, values };
    const before = filled.current.values;
    const changed = (Object.keys(values) as (keyof T)[]).filter(
      (key) => !sameContent(before[key], values[key]),
    );
    setDraft(
      changed.length
        ? () => apply(Object.fromEntries(changed.map((k) => [k, values[k]])) as Partial<T>)
        : null,
    );
    if (!changed.length) return;
    const timer = setTimeout(flushDraft, PAUSE);
    return () => clearTimeout(timer);
  });

  // The panel closes. A layout effect, to run before the next panel declares its own draft.
  useLayoutEffect(() => flushDraft, []);
}
