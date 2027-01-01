import { useState } from "react";
import { Columns3, List, Plus } from "lucide-react";
import { addToast } from "../../lib/errorReporter";
import { formatMoment } from "../../lib/format";
import { search } from "../../lib/search";
import { TASK_STATES, taskState } from "../../lib/tasks";
import { cn } from "../../lib/utils";
import { useTaskStore } from "../../stores/taskStore";
import { useUIStore } from "../../stores/uiStore";
import type { Task } from "../../types/task";
import { Button } from "../ui/button";
import { ErrorBox } from "../ui/field";
import { Input } from "../ui/input";
import { Block } from "../ui/page";
import { Select } from "../ui/select";
import { StatusIcon } from "../ui/status";
import { Segmented } from "../ui/tabs";
import TaskBoard, { TaskFacts } from "./TaskBoard";

const VIEW = "af-tasks-view";

function AddTask({ path }: { path: string }) {
  const add = useTaskStore((s) => s.add);
  const [title, setTitle] = useState("");
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!title.trim()) return;
    setTitle("");
    add(path, title).catch((e) => {
      setTitle(title);
      addToast(String(e));
    });
  };
  return (
    <form onSubmit={submit} className="flex min-w-48 flex-1 gap-2">
      <Input aria-label="New task" placeholder="What is there to do?" value={title} onChange={(e) => setTitle(e.target.value)} />
      <Button type="submit" variant="outline" disabled={!title.trim()}><Plus />Add</Button>
    </form>
  );
}

const SHOWN = [{ value: "open", label: "Not done" }, { value: "all", label: "All tasks" }, ...TASK_STATES.map(({ value, label }) => ({ value: value as string, label }))];
/** What waits for the user comes first. */
const ORDER = ["review", "doing", "todo", "done"];

function TaskList({ tasks }: { tasks: Task[] }) {
  const opened = useUIStore((s) => s.openedTask);
  const openTask = useUIStore((s) => s.openTask);
  const sorted = ORDER.flatMap((state) => tasks.filter((t) => t.state === state));
  return (
    <Block>
      {sorted.map((t) => (
        <button
          key={t.id}
          type="button"
          data-task={t.id}
          onClick={() => openTask(t.id)}
          className={cn("flex w-full items-center gap-3 px-4 py-2.5 text-left transition-colors duration-100 hover:bg-hover focus-visible:-outline-offset-2", opened === t.id && "bg-hover")}
        >
          <StatusIcon status={taskState(t.state).icon} />
          <span className="min-w-0 flex-1 truncate text-sm text-foreground">{t.title}</span>
          <TaskFacts task={t} />
          <span className="w-24 text-xs whitespace-nowrap text-muted">{taskState(t.state).label}</span>
          <span className="w-28 text-right text-xs whitespace-nowrap text-subtle tabular-nums">{formatMoment(t.moved_at)}</span>
        </button>
      ))}
      {sorted.length === 0 && <p className="px-4 py-4 text-sm text-subtle">No task here.</p>}
    </Block>
  );
}

/** The work to do in the project, as columns or as a list. */
export default function Tasks({ path }: { path: string }) {
  const tasks = useTaskStore((s) => s.tasks);
  const error = useTaskStore((s) => s.error);
  const [view, setView] = useState(localStorage.getItem(VIEW) === "list" ? "list" : "board");
  const [shown, setShown] = useState("open");
  const [typed, setTyped] = useState("");

  const found = search(tasks, typed, (t) => `${t.title} ${t.details}`);
  const choose = (next: string) => {
    setView(next);
    localStorage.setItem(VIEW, next);
  };
  if (error) return <ErrorBox>{error}</ErrorBox>;
  return (
    <>
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <AddTask path={path} />
        <Input aria-label="Search the tasks" placeholder="Search" className="w-40" value={typed} onChange={(e) => setTyped(e.target.value)} />
        {view === "list" && <Select aria-label="Tasks shown" className="w-32" value={shown} onValueChange={setShown} options={SHOWN} />}
        <Segmented
          aria-label="View"
          value={view}
          onValueChange={choose}
          className="h-8"
          items={[
            { value: "board", label: <><Columns3 className="size-3.5" />Board</> },
            { value: "list", label: <><List className="size-3.5" />List</> },
          ]}
        />
      </div>
      {view === "board" ? (
        <TaskBoard path={path} tasks={found} />
      ) : (
        <TaskList tasks={found.filter((t) => shown === "all" || (shown === "open" ? t.state !== "done" : t.state === shown))} />
      )}
    </>
  );
}
