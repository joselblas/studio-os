import { useMemo, useState } from "react";
import { api } from "../api";
import { DEPT_MAP, TASK_STATUSES } from "../studio/departments";
import type { AgentRun, Bootstrap, Task } from "../types";
import { Icon } from "../components/Icon";
import { TaskPeek } from "../components/Peek";
import { useStudio } from "../studio-context";

interface Props {
  data: Bootstrap;
  activeRuns: AgentRun[];
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

const COL_LABEL: Record<string, string> = {
  backlog: "Backlog",
  assigned: "Assigned",
  running: "Running",
  review: "Review",
  done: "Done",
};

const NEXT_STATUS: Record<string, string> = {
  backlog: "assigned",
  assigned: "running",
  running: "review",
  review: "done",
};

export function TasksView({ data, activeRuns, onReload, showToast }: Props) {
  const { ask } = useStudio();
  const [editing, setEditing] = useState<string | null>(null);
  const [filterAgent, setFilterAgent] = useState("all");

  const runningTaskIds = useMemo(
    () => new Set(activeRuns.filter((r) => r.status === "running").map((r) => r.task_id).filter(Boolean) as string[]),
    [activeRuns]
  );

  const tasks = useMemo(
    () => data.tasks.filter((t) => filterAgent === "all" || t.assigned_agent === filterAgent),
    [data.tasks, filterAgent]
  );

  const byStatus = (status: string) => tasks.filter((t) => t.status === status);

  const advance = async (task: Task) => {
    const next = NEXT_STATUS[task.status];
    if (!next) return;
    await api.updateTask({ id: task.id, status: next });
    await onReload();
    showToast(`"${task.title}" moved to ${next}`);
  };

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Tasks</div>
          <div className="view-subtitle">
            {tasks.filter((t) => t.status !== "done").length} open · {tasks.filter((t) => t.status === "done").length} done
          </div>
        </div>
        <div style={{ display: "flex", gap: 10 }}>
          <select value={filterAgent} onChange={(e) => setFilterAgent(e.target.value)} style={{ width: 180 }}>
            <option value="all">All agents</option>
            {data.agents.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>
          <button className="btn primary" onClick={() => ask("Create a task: ")}>
            <Icon name="plus" size={14} /> New task
          </button>
        </div>
      </div>

      <div className="kanban">
        {TASK_STATUSES.map((status) => (
          <div className="kanban-col" key={status}>
            <h3>
              {COL_LABEL[status]} <span>{byStatus(status).length}</span>
            </h3>
            {byStatus(status).map((task) => {
              const project = data.projects.find((p) => p.id === task.project_id);
              const agent = data.agents.find((a) => a.id === task.assigned_agent);
              const isRunning = runningTaskIds.has(task.id);
              return (
                <div className="kanban-card" key={task.id} onClick={() => setEditing(task.id)}>
                  <div className="title">{task.title}</div>
                  <div className="row">
                    <span className="badge" style={project ? { color: DEPT_MAP[project.department]?.color } : undefined}>
                      {project?.name ?? "No project"}
                    </span>
                    {task.is_sample && <span className="badge sample">sample</span>}
                  </div>
                  <div className="row" style={{ marginTop: 8 }}>
                    {agent ? (
                      <span style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 11.5, color: "var(--text-dim)" }}>
                        <span className="agent-avatar" style={{ background: agent.color, width: 18, height: 18, fontSize: 9 }}>
                          {agent.name.slice(0, 1)}
                        </span>
                        {agent.name}
                        {isRunning && <span className="badge live"><span className="dot" />working</span>}
                      </span>
                    ) : (
                      <span style={{ fontSize: 11.5, color: "var(--text-faint)" }}>unassigned</span>
                    )}
                    <span style={{ display: "flex", gap: 4 }}>
                      {status !== "done" && (
                        <button
                          className="btn ghost small"
                          title={NEXT_STATUS[status] ? `Move to ${NEXT_STATUS[status]}` : ""}
                          onClick={(e) => { e.stopPropagation(); advance(task); }}
                        >
                          →
                        </button>
                      )}
                      {status !== "done" && !isRunning && (
                        <button className="btn ghost small" title="Ask the studio to do it" onClick={(e) => { e.stopPropagation(); ask(`Prepare "${task.title}"${project && project.id !== "studio-inbox" ? ` for ${project.name}` : ""}`); }}>
                          <Icon name="play" size={11} />
                        </button>
                      )}
                    </span>
                  </div>
                </div>
              );
            })}
            {byStatus(status).length === 0 && (
              <div style={{ color: "var(--text-faint)", fontSize: 12, padding: "14px 6px", textAlign: "center" }}>
                Empty
              </div>
            )}
          </div>
        ))}
      </div>

      {editing && <TaskPeek id={editing} onClose={() => setEditing(null)} />}
    </div>
  );
}
