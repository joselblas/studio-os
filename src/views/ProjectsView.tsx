import { useMemo, useState } from "react";
import { ProjectPeek } from "../components/Peek";
import { useStudio } from "../studio-context";
import { DEPARTMENTS, DEPT_MAP, PROJECT_STATUSES } from "../studio/departments";
import type { Bootstrap } from "../types";
import { Icon } from "../components/Icon";

interface Props {
  /** When set, the view is scoped to one room: department filter hidden, new projects default to it. */
  scopeDept?: string;
  data: Bootstrap;
}

const STATUS_COLOR: Record<string, string> = {
  planning: "var(--st-plan)",
  active: "var(--st-ok)",
  review: "var(--st-warn)",
  done: "var(--st-idle)",
  paused: "var(--st-bad)",
};

export function ProjectsView({ data, scopeDept }: Props) {
  const { ask } = useStudio();
  const [filterDept, setFilterDept] = useState<string>("all");
  const [filterStatus, setFilterStatus] = useState<string>("all");
  const [editing, setEditing] = useState<string | null>(null);

  const projects = useMemo(() => {
    return data.projects.filter(
      (p) => p.id !== "studio-inbox" &&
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
            {projects.length} projects · {data.projects.filter((p) => p.status === "active").length} active
          </div>
        </div>
        <button className="btn primary" onClick={() => ask(scopeDept ? `Create a project in ${DEPT_MAP[scopeDept]?.name} called ` : "Create a project called ")}>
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
          <div>{data.projects.length ? "No projects match these filters." : "No projects yet. Ask for one."}</div>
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
                onClick={() => setEditing(p.id)}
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

      {editing && <ProjectPeek id={editing} onClose={() => setEditing(null)} />}
    </div>
  );
}
