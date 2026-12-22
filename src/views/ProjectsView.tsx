import { useMemo, useState } from "react";
import { api } from "../api";
import { DEPARTMENTS, DEPT_MAP, PROJECT_STATUSES } from "../studio/departments";
import type { Bootstrap, Project } from "../types";
import { Icon } from "../components/Icon";

interface Props {
  /** When set, the view is scoped to one room: department filter hidden, new projects default to it. */
  scopeDept?: string;
  data: Bootstrap;
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

const STATUS_COLOR: Record<string, string> = {
  planning: "var(--st-plan)",
  active: "var(--st-ok)",
  review: "var(--st-warn)",
  done: "var(--st-idle)",
  paused: "var(--st-bad)",
};

export function ProjectsView({ data, onReload, showToast, scopeDept }: Props) {
  const [filterDept, setFilterDept] = useState<string>("all");
  const [filterStatus, setFilterStatus] = useState<string>("all");
  const [editing, setEditing] = useState<Project | null>(null);
  const [creating, setCreating] = useState(false);

  const projects = useMemo(() => {
    return data.projects.filter(
      (p) =>
        (filterDept === "all" || p.department === filterDept) &&
        (filterStatus === "all" || p.status === filterStatus)
    );
  }, [data.projects, filterDept, filterStatus]);

  const tasksFor = (projectId: string) => data.tasks.filter((t) => t.project_id === projectId);

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Projects</div>
          <div className="view-subtitle">
            {data.projects.length} projects · {data.projects.filter((p) => p.status === "active").length} active
          </div>
        </div>
        <button className="btn primary" onClick={() => setCreating(true)}>
          <Icon name="plus" size={14} /> New project
        </button>
      </div>

      <div style={{ display: "flex", gap: 10, marginBottom: 18, flexWrap: "wrap" }}>
        {!scopeDept && <select value={filterDept} onChange={(e) => setFilterDept(e.target.value)} style={{ width: 190 }}>
          <option value="all">All departments</option>
          {DEPARTMENTS.map((d) => (
            <option key={d.id} value={d.id}>
              {d.name}
            </option>
          ))}
        </select>}
        <select value={filterStatus} onChange={(e) => setFilterStatus(e.target.value)} style={{ width: 160 }}>
          <option value="all">All statuses</option>
          {PROJECT_STATUSES.map((s) => (
            <option key={s} value={s}>
              {s}
            </option>
          ))}
        </select>
      </div>

      {projects.length === 0 ? (
        <div className="empty-state">
          <div className="big"><Icon name="projects" size={28} /></div>
          <div>No projects match these filters.</div>
          <button className="btn small" onClick={() => { setFilterDept("all"); setFilterStatus("all"); }}>
            Clear filters
          </button>
        </div>
      ) : (
        <div className="grid cols-3">
          {projects.map((p) => {
            const dept = DEPT_MAP[p.department];
            const tasks = tasksFor(p.id);
            const done = tasks.filter((t) => t.status === "done").length;
            const client = data.clients.find((c) => c.id === p.client_id);
            return (
              <div
                className="card"
                key={p.id}
                style={{ cursor: "pointer", borderTop: `3px solid ${dept?.color ?? "var(--ink-4)"}` }}
                onClick={() => setEditing(p)}
              >
                <div style={{ display: "flex", justifyContent: "space-between", gap: 8, alignItems: "flex-start" }}>
                  <div style={{ fontWeight: 700, fontSize: 14.5, lineHeight: 1.3 }}>{p.name}</div>
                  {p.is_sample && <span className="badge sample">sample</span>}
                </div>
                <div style={{ color: "var(--text-dim)", fontSize: 12, marginTop: 6, lineHeight: 1.45 }}>
                  {p.description || "No description."}
                </div>
                <div style={{ display: "flex", gap: 6, marginTop: 12, flexWrap: "wrap", alignItems: "center" }}>
                  <span className="badge" style={{ color: STATUS_COLOR[p.status] }}>
                    <span className="dot" /> {p.status}
                  </span>
                  <span className="badge">{dept?.name ?? p.department}</span>
                  {client && <span className="badge">{client.name}</span>}
                </div>
                <div style={{ marginTop: 12 }}>
                  <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11, color: "var(--text-faint)", marginBottom: 4 }}>
                    <span>Tasks</span>
                    <span>
                      {done}/{tasks.length}
                    </span>
                  </div>
                  <div className="progress-bar">
                    <div
                      className="fill"
                      style={{
                        width: tasks.length ? `${(done / tasks.length) * 100}%` : "0%",
                        animation: "none",
                        background: dept?.color,
                      }}
                    />
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {(creating || editing) && (
        <ProjectModal
          project={editing}
          defaultDepartment={scopeDept}
          data={data}
          onClose={() => { setCreating(false); setEditing(null); }}
          onSaved={async () => {
            setCreating(false);
            setEditing(null);
            await onReload();
            showToast(editing ? "Project updated" : "Project created");
          }}
        />
      )}
    </div>
  );
}

function ProjectModal({
  project,
  defaultDepartment,
  data,
  onClose,
  onSaved,
}: {
  project: Project | null;
  defaultDepartment?: string;
  data: Bootstrap;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [name, setName] = useState(project?.name ?? "");
  const [department, setDepartment] = useState(project?.department ?? defaultDepartment ?? "design");
  const [status, setStatus] = useState(project?.status ?? "planning");
  const [clientId, setClientId] = useState(project?.client_id ?? "");
  const [description, setDescription] = useState(project?.description ?? "");
  const [priority, setPriority] = useState(project?.priority ?? "medium");
  const [busy, setBusy] = useState(false);

  const save = async () => {
    if (!name.trim()) return;
    setBusy(true);
    try {
      if (project) {
        await api.updateProject({
          id: project.id,
          name: name.trim(),
          department,
          status,
          client_id: clientId || null,
          description: description.trim(),
          priority,
        });
      } else {
        await api.createProject({
          name: name.trim(),
          department,
          client_id: clientId || null,
          description: description.trim(),
          priority,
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
    if (!project) return;
    if (!confirm(`Delete project "${project.name}" and its tasks?`)) return;
    await api.deleteProject(project.id);
    onSaved();
  };

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h2>{project ? "Edit project" : "New project"}</h2>
        <div className="field">
          <label>Name</label>
          <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Project name" autoFocus />
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
          <div className="field">
            <label>Department</label>
            <select value={department} onChange={(e) => setDepartment(e.target.value)}>
              {DEPARTMENTS.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label>Status</label>
            <select value={status} onChange={(e) => setStatus(e.target.value)}>
              {PROJECT_STATUSES.map((s) => (
                <option key={s} value={s}>
                  {s}
                </option>
              ))}
            </select>
          </div>
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
          <div className="field">
            <label>Client</label>
            <select value={clientId ?? ""} onChange={(e) => setClientId(e.target.value)}>
              <option value="">No client</option>
              {data.clients.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label>Priority</label>
            <select value={priority} onChange={(e) => setPriority(e.target.value)}>
              <option value="low">Low</option>
              <option value="medium">Medium</option>
              <option value="high">High</option>
            </select>
          </div>
        </div>
        <div className="field">
          <label>Description</label>
          <textarea value={description} onChange={(e) => setDescription(e.target.value)} placeholder="What is this project about?" />
        </div>
        <div className="modal-actions">
          {project && (
            <button className="btn danger" onClick={remove} style={{ marginRight: "auto" }}>
              <Icon name="trash" size={13} /> Delete
            </button>
          )}
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button className="btn primary" onClick={save} disabled={busy || !name.trim()}>
            {project ? "Save" : "Create"}
          </button>
        </div>
      </div>
    </div>
  );
}