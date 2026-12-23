import { useMemo, useState } from "react";
import { TaskLine, TaskPeek } from "../components/Peek";
import { dayWord, localDate, useStudio } from "../studio-context";
import { CalendarView } from "./CalendarView";

/** The month, and the tasks beside it. Ticking a box is all there is to do. */
export function AgendaView() {
  const { data, reload, toast, ask } = useStudio();
  const [open, setOpen] = useState<string | null>(null);
  const groups = useMemo(() => {
    const today = localDate(), week = localDate(7);
    const rank: Record<string, number> = { high: 0, medium: 1, low: 2 };
    const t = data.tasks.filter((x) => x.status !== "done").sort((a, b) => (a.due ?? "9").localeCompare(b.due ?? "9") || rank[a.priority] - rank[b.priority]);
    return [
      ["Late", t.filter((x) => x.due && x.due < today)],
      ["Today", t.filter((x) => x.due === today)],
      ["This week", t.filter((x) => x.due && x.due > today && x.due <= week)],
      ["Later", t.filter((x) => x.due && x.due > week)],
      ["No date", t.filter((x) => !x.due)],
      ["Done lately", data.tasks.filter((x) => x.status === "done").sort((a, b) => (b.completed_at ?? "").localeCompare(a.completed_at ?? "")).slice(0, 5)],
    ].filter((g) => g[1].length) as [string, typeof t][];
  }, [data.tasks]);
  return (
    <div className="agenda">
      <CalendarView data={data} onReload={reload} showToast={toast} />
      <aside className="agenda-tasks" aria-label="Tasks">
        <header><h2>Tasks</h2><button className="btn small" onClick={() => ask("Create a task: ")}>New task</button></header>
        {groups.length === 0 && <p className="muted">No open tasks. Say "I have to…" and it lands here.</p>}
        {groups.map(([name, list]) => (
          <section key={name}><h3 data-late={name === "Late" ? "" : undefined}>{name}</h3>
            {list.map((t) => <div key={t.id} className="agenda-line"><TaskLine id={t.id} showProject onOpen={() => setOpen(t.id)} />{t.due && name !== "Today" && name !== "Done lately" && <time>{dayWord(t.due)}</time>}</div>)}
          </section>
        ))}
      </aside>
      {open && <TaskPeek id={open} onClose={() => setOpen(null)} />}
    </div>
  );
}
