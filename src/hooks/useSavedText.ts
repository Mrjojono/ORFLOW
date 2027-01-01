import { useEffect, useRef, useState } from "react";

const PAUSE = 400;

/**
 * A text that is saved when the user pauses, leaves the field or the page. What is saved can
 * differ a little from what was typed: the field only shows it once the user has left.
 */
export function useSavedText(saved: string, save: (text: string) => void) {
  const [text, setText] = useState(saved);
  const latest = useRef({ text, saved, save });
  latest.current = { text, saved, save };
  const given = useRef(saved);
  const typing = useRef(false);
  /** It changed while the user was typing. */
  const missed = useRef(false);
  const flush = () => {
    const { text, save } = latest.current;
    if (text === given.current) return;
    given.current = text;
    missed.current = false;
    save(text);
  };
  const follow = () => {
    const { text, saved } = latest.current;
    if (text !== given.current || saved === given.current) return;
    missed.current = typing.current;
    if (typing.current) return;
    given.current = saved;
    setText(saved);
  };
  useEffect(follow, [saved]);
  useEffect(() => {
    const timer = setTimeout(flush, PAUSE);
    return () => clearTimeout(timer);
  }, [text]);
  useEffect(() => flush, []);
  const onChange = (e: { target: { value: string } }) => {
    typing.current = true;
    setText(e.target.value);
  };
  const onBlur = () => {
    typing.current = false;
    flush();
    if (missed.current) follow();
  };
  return { value: text, onChange, onBlur };
}
