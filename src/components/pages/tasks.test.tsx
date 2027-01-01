// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useSavedText } from "../../hooks/useSavedText";
import { useUIStore } from "../../stores/uiStore";
import type { Task } from "../../types/task";
import TaskBoard from "./TaskBoard";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let host: HTMLElement;
let root: Root;

beforeEach(() => {
  vi.useFakeTimers();
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  useUIStore.setState({ openedTask: null });
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
  vi.useRealTimers();
});

const task: Task = { id: 1, title: "one", details: "", state: "todo", created_at: "", moved_at: "", runs: 0, cost_usd: 0, last_run: null, feedback: 0 };

it("opens a card with the keyboard after one was dragged", async () => {
  await act(async () => root.render(<TaskBoard path="/A" tasks={[task]} />));
  const card = host.querySelector<HTMLElement>("[data-task]")!;
  const fire = (on: EventTarget, event: Event) => act(async () => void on.dispatchEvent(event));
  const pointer = (type: string, clientX: number) => new PointerEvent(type, { bubbles: true, button: 0, clientX });
  const click = (detail: number) => new MouseEvent("click", { bubbles: true, detail });
  await fire(card, pointer("pointerdown", 0));
  await fire(window, pointer("pointermove", 60));
  await fire(window, pointer("pointerup", 60));
  await fire(card, click(1)); // dropped on itself
  expect(useUIStore.getState().openedTask).toBeNull();
  await fire(card, click(0)); // what Enter does
  expect(useUIStore.getState().openedTask).toBe(1);
});

it("leaves a text alone while it is typed, then shows it as it was saved", async () => {
  let saved = "Fix";
  const save = vi.fn((text: string) => { saved = text.trim(); });
  let field!: ReturnType<typeof useSavedText>;
  const Title = () => { field = useSavedText(saved, save); return null; };
  const show = () => act(async () => root.render(<Title />));
  const type = (value: string) => act(async () => field.onChange({ target: { value } }));
  const pause = async () => { await act(async () => void vi.advanceTimersByTime(500)); await show(); };
  await show();
  await type("Fix the ");
  await pause();
  expect([saved, field.value]).toEqual(["Fix the", "Fix the "]);
  await type("Fix the cart ");
  await pause();
  await act(async () => field.onBlur());
  expect([saved, field.value, save.mock.calls.length]).toEqual(["Fix the cart", "Fix the cart", 2]);
  // Changed elsewhere, with nobody typing
  saved = "Other";
  await show();
  expect(field.value).toBe("Other");
});

it("does not put an older text back when the field is left before the new one is saved", async () => {
  let field!: ReturnType<typeof useSavedText>;
  const Title = () => { field = useSavedText("old", () => {}); return null; };
  await act(async () => root.render(<Title />));
  await act(async () => field.onChange({ target: { value: "new" } }));
  await act(async () => void vi.advanceTimersByTime(500));
  await act(async () => field.onBlur());
  expect(field.value).toBe("new");
});
