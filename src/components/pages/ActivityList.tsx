import { useEffect, useState, type ReactNode } from "react";
import { ArrowRight, ListPlus, MessageSquare, Plus, Trash2, type LucideIcon } from "lucide-react";
import { formatMoment } from "../../lib/format";
import { statusName } from "../../lib/runs";
import { taskState } from "../../lib/tasks";
import { listActivity } from "../../lib/tauri";
import { useRunStore } from "../../stores/runStore";
import { useTaskStore } from "../../stores/taskStore";
import { useUIStore } from "../../stores/uiStore";
import type { Activity } from "../../types/task";
import { Button } from "../ui/button";
import { Block } from "../ui/page";
import { StatusIcon } from "../ui/status";

const FIRST = 8;
const MORE = 30;

const ICONS: Record<Exclude<Activity["what"], "run">, LucideIcon> = { added: Plus, moved: ArrowRight, removed: Trash2, feedback: MessageSquare, planned: ListPlus };

function Link({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return <button type="button" onClick={onClick} className="text-foreground hover:underline">{children}</button>;
}

function Line({ item }: { item: Activity }) {
  const { openTask, examine, setHistoryView, goTo } = useUIStore.getState();
  const showTask = (title: string) => (item.task_id === null ? <span className="text-foreground">{title}</span> : <Link onClick={() => openTask(item.task_id)}>{title}</Link>);
  const showRun = () => {
    examine(item.run_id);
    setHistoryView("runs");
    goTo("history");
  };
  const Icon = item.what === "run" ? null : ICONS[item.what];
  return (
    <div className="flex items-center gap-3 px-4 py-2 text-sm text-muted">
      {Icon ? <Icon aria-hidden className="size-3.5 shrink-0 text-subtle" /> : <StatusIcon status={item.detail ?? "pending"} />}
      <p className="min-w-0 flex-1 truncate">
        {item.what === "run" && <><Link onClick={showRun}>{item.title}</Link>: {statusName(item.detail ?? "")}{item.task_title && <>, for {showTask(item.task_title)}</>}</>}
        {item.what === "added" && <>New task: {showTask(item.title)}</>}
        {item.what === "moved" && <>{showTask(item.title)}: {taskState(item.detail).label.toLowerCase()}</>}
        {item.what === "removed" && <>Task deleted: {showTask(item.title)}</>}
        {item.what === "feedback" && <>A user said: <span className="text-foreground">{item.title}</span></>}
        {item.what === "planned" && <>Task made from feedback: {showTask(item.title)}</>}
      </p>
      <span className="text-right text-xs whitespace-nowrap text-subtle tabular-nums">{formatMoment(item.at)}</span>
    </div>
  );
}

/** What happened in the project, the latest first. */
export default function ActivityList({ path }: { path: string }) {
  const [items, setItems] = useState<Activity[]>([]);
  const [count, setCount] = useState(FIRST);
  // Whatever changes here is told by one of these
  const tasks = useTaskStore((s) => s.tasks);
  const feedback = useTaskStore((s) => s.feedback);
  const history = useRunStore((s) => s.persistedHistory);
  const goTo = useUIStore((s) => s.goTo);
  useEffect(() => {
    let current = true;
    listActivity(path, count + 1).then((all) => current && setItems(all), () => {});
    return () => { current = false; };
  }, [path, count, tasks, feedback, history]);
  if (items.length === 0) return null;
  return (
    <Block title="Activity" action={<Button size="sm" variant="ghost" onClick={() => goTo("history")}>All the runs</Button>}>
      {items.slice(0, count).map((item, i) => <Line key={`${item.at} ${item.what} ${item.run_id ?? i}`} item={item} />)}
      {items.length > count && <div className="px-2 py-1"><Button size="sm" variant="ghost" onClick={() => setCount(count + MORE)}>Show more</Button></div>}
    </Block>
  );
}
