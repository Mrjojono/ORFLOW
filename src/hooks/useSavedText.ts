import { useEffect, useRef, useState } from "react";

const PAUSE = 400;

/** A text that is saved when the user pauses, leaves the field or the page. */
export function useSavedText(saved: string, save: (text: string) => void) {
  const [text, setText] = useState(saved);
  const latest = useRef({ text, saved, save });
  latest.current = { text, saved, save };
  const given = useRef(saved);
  const flush = () => {
    const { text, save } = latest.current;
    if (text === given.current) return;
    given.current = text;
    save(text);
  };
  useEffect(() => {
    // Changed elsewhere, while nothing was being typed here
    if (latest.current.text === given.current && saved !== given.current) {
      given.current = saved;
      setText(saved);
    }
  }, [saved]);
  useEffect(() => {
    const timer = setTimeout(flush, PAUSE);
    return () => clearTimeout(timer);
  }, [text]);
  useEffect(() => flush, []);
  return { value: text, onChange: (e: { target: { value: string } }) => setText(e.target.value), onBlur: flush };
}
