import { useEffect, useState, type ReactNode } from "react";
import { api } from "../api";
import { DEPARTMENTS, PROJECT_STATUSES, TASK_STATUSES } from "../studio/departments";
import { useStudio } from "../studio-context";

/** Text that turns into its own editor when you click it, and saves when you leave. */
export function Editable({ value, onSave, label, empty, multiline, className }: { value: string; onSave: (v: string) => Promise<unknown>; label: string; empty?: string; multiline?: boolean; className?: string }) {
  const { toast, reload } = useStudio();
  const [v, setV] = useState<string | null>(null);
  const save = async () => {
    const next = v?.trim() ?? "";
    setV(null);
    if (next === value || (!next && !empty)) return;
    try { await onSave(next); await reload(); } catch (e) { toast(String(e), true); }
  };
  if (v === null) return <button className={`editable ${className ?? ""}`} data-empty={value ? undefined : ""} onClick={() => setV(value)} title={`Edit ${label.toLowerCase()}`}>{value || empty}</button>;
  const common = { autoFocus: true, value: v, "aria-label": label, className: `editable-on ${className ?? ""}`, onBlur: () => void save() };
  return multiline
    ? <textarea {...common} rows={4} onChange={(e) => setV(e.target.value)} onKeyDown={(e) => { if (e.key === "Escape") setV(null); }} />
    : <input {...common} onChange={(e) => setV(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") void save(); if (e.key === "Escape") { e.stopPropagation(); setV(null); } }} />;
}

/** A value picked in place. Saves at once. */
export function Pick({ value, options, onSave, label }: { value: string; options: [string, string][]; onSave: (v: string) => Promise<unknown>; label: string }) {
  const { toast, reload } = useStudio();
  return (
    <label className="pick"><span>{label}</span>
      <select value={value} onChange={(e) => { onSave(e.target.value).then(reload).catch((err) => toast(String(err), true)); }}>{options.map(([id, name]) => <option key={id} value={id}>{name}</option>)}</select>
    </label>
  );
}

function Remove({ what, onRemove }: { what: string; onRemove: () => Promise<unknown> }) {
  const { toast, reload } = useStudio();
  const [sure, setSure] = useState(false);
  return sure
    ? <span className="sure">Remove {what}? <button className="btn danger small" onClick={() => onRemove().then(reload).catch((e) => toast(String(e), true))}>Remove</button><button className="btn small" onClick={() => setSure(false)}>No</button></span>
    : <button className="btn ghost small" onClick={() => setSure(true)}>Remove</button>;
}

function Sheet({ label, onClose, children }: { label: string; onClose: () => void; children: ReactNode }) {
  useEffect(() => {
    const f = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", f);
    return () => window.removeEventListener("keydown", f);
  }, [onClose]);
  return (
    <div className="sheet-back" onClick={onClose}>
      <aside className="sheet" role="dialog" aria-modal="true" aria-label={label} onClick={(e) => e.stopPropagation()}>
        <button className="btn ghost small sheet-close" onClick={onClose}>Close</button>
        {children}
      </aside>
    </div>
  );
}

const cap = (s: string) => s[0].toUpperCase() + s.slice(1);

export function ProjectPeek({ id, onClose }: { id: string; onClose: () => void }) {
  const { data, ask, go } = useStudio();
  const p = data.projects.find((x) => x.id === id);
  if (!p) return null;
  const tasks = data.tasks.filter((t) => t.project_id === id && t.status !== "done");
  return (
    <Sheet label={p.name} onClose={onClose}>
      <h2><Editable label="Name" value={p.name} onSave={(name) => api.updateProject({ id, name })} /></h2>
      <Editable label="Description" multiline value={p.description} empty="Say what this project is about" onSave={(description) => api.updateProject({ id, description })} />
      <div className="picks">
        <Pick label="Status" value={p.status} options={PROJECT_STATUSES.map((s) => [s, cap(s)])} onSave={(status) => api.updateProject({ id, status })} />
        <Pick label="Room" value={p.department} options={DEPARTMENTS.map((d) => [d.id, d.name])} onSave={(department) => api.updateProject({ id, department })} />
        <Pick label="Client" value={p.client_id ?? ""} options={[["", "None"], ...data.clients.map((c) => [c.id, c.name] as [string, string])]} onSave={(client_id) => api.updateProject({ id, client_id })} />
      </div>
      {p.workspace_path && <p className="muted">{p.workspace_path}</p>}
      <h3>Open tasks</h3>
      {tasks.length === 0 ? <p className="muted">None.</p> : tasks.map((t) => <TaskLine key={t.id} id={t.id} />)}
      <div className="sheet-actions">
        <button className="btn primary small" onClick={() => { onClose(); go(p.department, id); }}>Open in its room</button>
        <button className="btn small" onClick={() => { onClose(); ask(`Create a task in ${p.name}: `); }}>Add a task</button>
        <Remove what="this project" onRemove={() => api.deleteProject(id).then(onClose)} />
      </div>
    </Sheet>
  );
}

export function TaskPeek({ id, onClose }: { id: string; onClose: () => void }) {
  const { data, ask } = useStudio();
  const t = data.tasks.find((x) => x.id === id);
  if (!t) return null;
  const project = data.projects.find((p) => p.id === t.project_id);
  return (
    <Sheet label={t.title} onClose={onClose}>
      <h2><Editable label="Task" value={t.title} onSave={(title) => api.updateTask({ id, title })} /></h2>
      <p className="muted">{project?.name}</p>
      <Editable label="Notes" multiline value={t.description} empty="Add a note" onSave={(description) => api.updateTask({ id, description })} />
      <div className="picks">
        <Pick label="Status" value={t.status} options={TASK_STATUSES.map((s) => [s, cap(s)])} onSave={(status) => api.updateTask({ id, status })} />
        <Pick label="Priority" value={t.priority} options={[["high", "High"], ["medium", "Medium"], ["low", "Low"]]} onSave={(priority) => api.updateTask({ id, priority })} />
        <label className="pick"><span>Due</span><DueInput id={id} due={t.due} /></label>
      </div>
      <div className="sheet-actions">
        <button className="btn primary small" onClick={() => { onClose(); ask(`Prepare "${t.title}"${project && project.id !== "studio-inbox" ? ` for ${project.name}` : ""}`); }}>Ask the studio to do it</button>
        <Remove what="this task" onRemove={() => api.deleteTask(id).then(onClose)} />
      </div>
    </Sheet>
  );
}

function DueInput({ id, due }: { id: string; due: string | null }) {
  const { reload, toast } = useStudio();
  return <input type="date" value={due ?? ""} onChange={(e) => { api.updateTask({ id, due: e.target.value }).then(reload).catch((err) => toast(String(err), true)); }} />;
}

/** One task with its box. Ticking it is the whole interaction. */
export function TaskLine({ id, onOpen, showProject }: { id: string; onOpen?: () => void; showProject?: boolean }) {
  const { data, reload, toast } = useStudio();
  const t = data.tasks.find((x) => x.id === id);
  if (!t) return null;
  const done = t.status === "done";
  const project = data.projects.find((p) => p.id === t.project_id);
  return (
    <div className="task-line" data-done={done ? "" : undefined}>
      <input type="checkbox" checked={done} aria-label={`Done: ${t.title}`} onChange={() => { api.updateTask({ id, status: done ? "backlog" : "done" }).then(reload).catch((e) => toast(String(e), true)); }} />
      <button onClick={onOpen} disabled={!onOpen}><span>{t.title}</span>{showProject && project && project.id !== "studio-inbox" && <small>{project.name}</small>}</button>
    </div>
  );
}

export function ClientDetail({ id }: { id: string }) {
  const { data, ask, go } = useStudio();
  const c = data.clients.find((x) => x.id === id);
  if (!c) return null;
  const projects = data.projects.filter((p) => p.client_id === id);
  return (
    <div className="client-detail">
      <h2><Editable label="Name" value={c.name} onSave={(name) => api.updateClient({ id, name })} /></h2>
      <dl>
        <dt>Company</dt><dd><Editable label="Company" value={c.company} empty="Add" onSave={(company) => api.updateClient({ id, company })} /></dd>
        <dt>Email</dt><dd><Editable label="Email" value={c.email} empty="Add" onSave={(email) => api.updateClient({ id, email })} /></dd>
        <dt>Notes</dt><dd><Editable label="Notes" multiline value={c.notes} empty="Add" onSave={(notes) => api.updateClient({ id, notes })} /></dd>
      </dl>
      <div className="picks"><Pick label="Status" value={c.status} options={[["active", "Active"], ["prospect", "Prospect"], ["archived", "Archived"]]} onSave={(status) => api.updateClient({ id, status })} /></div>
      <h3>Projects</h3>
      {projects.length === 0 && <p className="muted">None yet.</p>}
      {projects.map((p) => <button key={p.id} className="floor-row" onClick={() => go(p.department, p.id)}><time>{p.status}</time><span>{p.name}</span></button>)}
      <div className="sheet-actions">
        <button className="btn primary small" onClick={() => ask(`Prepare a proposal for ${c.name}: `)}>Prepare a proposal</button>
        <button className="btn small" onClick={() => ask(`Create a project for ${c.name}: `)}>New project</button>
        <button className="btn small" onClick={() => ask(`Schedule a call with ${c.name} `)}>Schedule a call</button>
        <Remove what="this client" onRemove={() => api.deleteClient(id)} />
      </div>
    </div>
  );
}
