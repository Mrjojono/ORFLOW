import { useState } from "react";
import { ListPlus, Trash2 } from "lucide-react";
import { addToast } from "../../lib/errorReporter";
import { formatMoment } from "../../lib/format";
import { useTaskStore } from "../../stores/taskStore";
import { useUIStore } from "../../stores/uiStore";
import type { Feedback } from "../../types/task";
import { Button } from "../ui/button";
import { ErrorBox, Field } from "../ui/field";
import { Input, Textarea } from "../ui/input";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "../ui/menu";
import { Block } from "../ui/page";
import { Segmented } from "../ui/tabs";

const warn = (e: unknown) => addToast(String(e));

function AddFeedback({ path }: { path: string }) {
  const say = useTaskStore((s) => s.say);
  const [text, setText] = useState("");
  const [source, setSource] = useState("");
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    say(path, text, source).then(() => { setText(""); setSource(""); }, warn);
  };
  return (
    <form onSubmit={submit} className="mb-6 flex flex-col gap-3 rounded-lg border border-border bg-surface p-4">
      <Field label="What a user said">
        {(id) => <Textarea id={id} rows={3} placeholder="Paste a message, or write it in your own words" value={text} onChange={(e) => setText(e.target.value)} />}
      </Field>
      <div className="flex items-end gap-2">
        <Field label="From" className="flex-1">
          {(id) => <Input id={id} placeholder="Who said it, or where (optional)" value={source} onChange={(e) => setSource(e.target.value)} />}
        </Field>
        <Button type="submit" variant="primary" disabled={!text.trim()}>Keep it</Button>
      </div>
      <p className="text-xs text-subtle">Kept on this computer, not in the folder of the project. An agent only reads it once it is in a task that you run.</p>
    </form>
  );
}

function Item({ path, item }: { path: string; item: Feedback }) {
  const { sort, plan, forgetFeedback } = useTaskStore.getState();
  const tasks = useTaskStore((s) => s.tasks).filter((t) => t.state !== "done");
  const openTask = useUIStore((s) => s.openTask);
  const { task, aside } = item;
  return (
    <div data-feedback={item.id} className="px-4 py-3">
      <p className="text-sm break-words whitespace-pre-wrap text-secondary">{item.text}</p>
      <div className="mt-2 flex min-h-7 flex-wrap items-center gap-2 text-xs text-subtle tabular-nums">
        <span className="min-w-0 flex-1 truncate">{[item.source, formatMoment(item.created_at), aside && "put aside"].filter(Boolean).join(", ")}</span>
        {task ? (
          <>
            <button type="button" onClick={() => openTask(task.id)} className="max-w-64 truncate text-secondary hover:text-foreground hover:underline">Task: {task.title}</button>
            <Button size="sm" variant="ghost" onClick={() => void sort(path, item.id, null).catch(warn)}>Detach</Button>
          </>
        ) : aside ? (
          <>
            <Button size="sm" variant="ghost" onClick={() => void sort(path, item.id, null).catch(warn)}>Look at it again</Button>
            <Button size="icon-sm" variant="ghost" aria-label="Delete it" title="Delete it" className="hover:enabled:text-danger" onClick={() => void forgetFeedback(path, item.id).catch(warn)}><Trash2 className="!size-3.5" /></Button>
          </>
        ) : (
          <>
            <Button size="sm" variant="ghost" onClick={() => void sort(path, item.id, null, true).catch(warn)}>Put aside</Button>
            {tasks.length > 0 && (
              <Menu>
                <MenuTrigger asChild><Button size="sm" variant="ghost">Add to a task</Button></MenuTrigger>
                <MenuContent align="end" className="max-w-80 min-w-48">
                  {tasks.map((t) => <MenuItem key={t.id} onSelect={() => void sort(path, item.id, t.id).catch(warn)}><span className="min-w-0 truncate">{t.title}</span></MenuItem>)}
                </MenuContent>
              </Menu>
            )}
            <Button size="sm" variant="outline" onClick={() => void plan(path, item.id).then(openTask, warn)}><ListPlus />Make a task</Button>
          </>
        )}
      </div>
    </div>
  );
}

/** Not answered yet: no task, and not put aside. */
export const isNew = (f: Feedback) => !f.task && !f.aside;

/** What users said of the project, to be turned into work. */
export default function FeedbackPage({ path }: { path: string }) {
  const feedback = useTaskStore((s) => s.feedback);
  const error = useTaskStore((s) => s.error);
  const [shown, setShown] = useState<"new" | "all">("new");
  if (error) return <ErrorBox>{error}</ErrorBox>;
  const items = feedback.filter((f) => shown === "all" || isNew(f));
  return (
    <>
      <AddFeedback path={path} />
      <Block
        title={shown === "new" ? "To look at" : "All feedback"}
        action={<Segmented aria-label="Feedback shown" value={shown} onValueChange={setShown} items={[{ value: "new", label: "To look at" }, { value: "all", label: "All" }]} />}
      >
        {items.map((f) => <Item key={f.id} path={path} item={f} />)}
        {items.length === 0 && <p className="px-4 py-4 text-sm text-subtle">{feedback.length === 0 ? "Nothing yet." : "Everything was looked at."}</p>}
      </Block>
    </>
  );
}
