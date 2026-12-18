import { useMemo, useState } from "react";
import { api } from "../api";
import { DEPT_MAP, TASK_STATUSES } from "../studio/departments";
import type { AgentRun, Bootstrap, Task } from "../types";
import { Icon } from "../components/Icon";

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
  const [creating, setCreating] = useState(false);
  const [editing, setEditing] = useState<Task | null>(null);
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

  const runTask = async (task: Task) => {
    if (!task.assigned_agent) {
      showToast("Assign an agent first", true);
      return;
    }
    try {
      await api.runAgentTask(task.assigned_agent, task.id, task.project_id);
      await api.updateTask({ id: task.id, status: "running" });
      await onReload();
      showToast("Task sent to the agent");
    } catch (e) {
      showToast(String(e), true);
    }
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
          <button className="btn primary" onClick={() => setCreating(true)}>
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
                <div className="kanban-card" key={task.id} onClick={() => setEditing(task)}>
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
                      {agent && status !== "done" && !isRunning && (
                        <button
                          className="btn ghost small"
                          title="Run with agent"
                          onClick={(e) => { e.stopPropagation(); runTask(task); }}
                        >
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

      {(creating || editing) && (
        <TaskModal
          task={editing}
          data={data}
          onClose={() => { setCreating(false); setEditing(null); }}
          onSaved={async () => {
            setCreating(false);
            setEditing(null);
            await onReload();
            showToast(editing ? "Task updated" : "Task created");
          }}
        />
      )}
    </div>
  );
}

function TaskModal({
  task,
  data,
  onClose,
  onSaved,
}: {
  task: Task | null;
  data: Bootstrap;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [title, setTitle] = useState(task?.title ?? "");
  const [description, setDescription] = useState(task?.description ?? "");
  const [projectId, setProjectId] = useState(task?.project_id ?? data.projects[0]?.id ?? "");
  const [agentId, setAgentId] = useState(task?.assigned_agent ?? "");
  const [priority, setPriority] = useState(task?.priority ?? "medium");
  const [busy, setBusy] = useState(false);

  const save = async () => {
    if (!title.trim() || !projectId) return;
    setBusy(true);
    try {
      if (task) {
        await api.updateTask({
          id: task.id,
          title: title.trim(),
          description: description.trim(),
          priority,
          assigned_agent: agentId || null,
        });
      } else {
        await api.createTask({
          project_id: projectId,
          title: title.trim(),
          description: description.trim(),
          priority,
          assigned_agent: agentId || null,
        });
      }
      onSaved();
    } catch (e) {
      alert(String(e));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!task) return;
    if (!confirm(`Delete task "${task.title}"?`)) return;
    await api.deleteTask(task.id);
    onSaved();
  };

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h2>{task ? "Edit task" : "New task"}</h2>
        <div className="field">
          <label>Title</label>
          <input value={title} onChange={(e) => setTitle(e.target.value)} placeholder="What needs doing?" autoFocus />
        </div>
        <div className="field">
          <label>Description</label>
          <textarea value={description} onChange={(e) => setDescription(e.target.value)} />
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
          <div className="field">
            <label>Project</label>
            <select value={projectId} onChange={(e) => setProjectId(e.target.value)} disabled={!!task}>
              {data.projects.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label>Assign agent</label>
            <select value={agentId} onChange={(e) => setAgentId(e.target.value)}>
              <option value="">Unassigned</option>
              {data.agents.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name} — {a.role}
                </option>
              ))}
            </select>
          </div>
        </div>
        <div className="field">
          <label>Priority</label>
          <select value={priority} onChange={(e) => setPriority(e.target.value)}>
            <option value="low">Low</option>
            <option value="medium">Medium</option>
            <option value="high">High</option>
          </select>
        </div>
        <div className="modal-actions">
          {task && (
            <button className="btn danger" onClick={remove} style={{ marginRight: "auto" }}>
              <Icon name="trash" size={13} /> Delete
            </button>
          )}
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button className="btn primary" onClick={save} disabled={busy || !title.trim()}>
            {task ? "Save" : "Create"}
          </button>
        </div>
      </div>
    </div>
  );
}