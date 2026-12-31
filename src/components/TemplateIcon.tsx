import { BookOpen, Bug, Rocket, Search, Sparkles, Tag, Ticket, Workflow, Wrench, type LucideIcon } from "lucide-react";

const ICONS: Record<string, LucideIcon> = {
  search: Search,
  bug: Bug,
  rocket: Rocket,
  ticket: Ticket,
  tag: Tag,
  sparkles: Sparkles,
  book: BookOpen,
  wrench: Wrench,
};

/** The icon of a template, in a flat square. */
export default function TemplateIcon({ icon }: { icon: string }) {
  const Icon = ICONS[icon] ?? Workflow;
  return (
    <span className="flex size-8 shrink-0 items-center justify-center rounded-md border border-border bg-hover text-muted">
      <Icon aria-hidden className="size-4" strokeWidth={1.75} />
    </span>
  );
}
