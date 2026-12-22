import { useCallback, useEffect, useMemo, useState } from "react";
import { api } from "../api";
import type { ProjectIntel, QueueItem } from "../types";
import { Icon } from "./Icon";

interface Props {
  projectId: string;
  showToast: (msg: string, error?: boolean) => void;
}

type Tab = "state" | "queue" | "visual" | "dev" | "knowledge" | "history";
const TABS: { id: Tab; label: string }[] = [
  { id: "state", label: "State" },
  { id: "queue", label: "Work queue" },
  { id: "visual", label: "Visual production" },
  { id: "dev", label: "Development" },
  { id: "knowledge", label: "Knowledge" },
  { id: "history", label: "History" },
];

// Evidence vocabulary. A queue state is a claim made by the project's own files.
const CLAIM: Record<string, { label: string; color: string }> = {
  implemented: { label: "Implemented (claimed)", color: "var(--st-ok)" },
  in_progress: { label: "In progress", color: "var(--blue)" },
  proposed: { label: "Proposed", color: "var(--ink-2)" },
  blocked: { label: "Blocked", color: "var(--st-bad)" },
};

function Claim({ c }: { c: string }) {
  const v = CLAIM[c] ?? { label: "Unknown", color: "var(--ink-3)" };
  return (
    <span className="badge" style={{ color: v.color }}>
      <span className="dot" /> {v.label}
    </span>
  );
}

export function ProjectIntelPanel({ projectId, showToast }: Props) {
  const [intel, setIntel] = useState<ProjectIntel | null>(null);
  const [tab, setTab] = useState<Tab>("state");
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      setIntel(await api.getProjectIntel(projectId));
    } catch (e) {
      showToast(String(e), true);
    }
  }, [projectId, showToast]);

  useEffect(() => {
    setIntel(null);
    load();
  }, [load]);

  const rescan = async () => {
    setBusy(true);
    try {
      await api.scanProject(projectId);
      await load();
      showToast("Project rescanned. Nothing in the repository was changed.");
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setBusy(false);
    }
  };

  if (!intel) return <div className="intel-loading">Reading project…</div>;
  const s = intel.snapshot;
  if (intel.project.adapter_kind === "none") {
    return (
      <div className="empty-state">
        <div className="big"><Icon name="projects" size={28} /></div>
        <div>This project has no linked workspace, so there is no repository intelligence to show. Its tasks, agents and chat still work.</div>
      </div>
    );
  }

  return (
    <div className="intel">
      <div className="intel-bar">
        <div className="readonly-note">
          <Icon name="check" size={13} /> Read-only. Studio OS reads <code>{intel.project.workspace_path}</code> and never writes, commits or pushes.
        </div>
        <span className="muted">{intel.scanned_at ? `scanned ${intel.scanned_at}` : "not scanned yet"}</span>
        <button className={`btn small ${busy ? "loading" : ""}`} onClick={rescan} disabled={busy}>
          Rescan
        </button>
      </div>
      <div className="lab-tabs" role="tablist">
        {TABS.map((t) => (
          <button key={t.id} role="tab" aria-selected={tab === t.id} className={`lab-tab ${tab === t.id ? "active" : ""}`} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      {!s ? (
        <div className="empty-state">
          <div>No scan stored yet.</div>
          <button className="btn primary small" onClick={rescan}>Scan now</button>
        </div>
      ) : (
        <>
          {tab === "state" && <StateTab intel={intel} />}
          {tab === "queue" && <QueueTab items={s.queue.items} note={s.queue.note} />}
          {tab === "visual" && <VisualTab s={s} />}
          {tab === "dev" && <DevTab s={s} />}
          {tab === "knowledge" && <KnowledgeTab intel={intel} />}
          {tab === "history" && <HistoryTab intel={intel} />}
        </>
      )}
    </div>
  );
}

function StateTab({ intel }: { intel: ProjectIntel }) {
  const s = intel.snapshot!;
  const q = s.queue;
  return (
    <div>
      <div className="stats-row">
        <div className="stat-card"><div className="label">Claimed done</div><div className="value">{q.done}</div><div className="hint">of {q.total} queue items</div></div>
        <div className="stat-card"><div className="label">In progress</div><div className="value" style={{ color: "var(--blue)" }}>{q.doing}</div></div>
        <div className="stat-card"><div className="label">Proposed</div><div className="value">{q.todo}</div></div>
        <div className="stat-card"><div className="label">Blocked</div><div className="value" style={{ color: q.blocked ? "var(--st-bad)" : undefined }}>{q.blocked}</div></div>
        <div className="stat-card"><div className="label">Uncommitted</div><div className="value">{s.git.dirty_count ?? "?"}</div><div className="hint">{s.git.branch} @ {s.git.head}</div></div>
      </div>
      <div className="evidence-legend">
        <span className="eyebrow">Reading the states</span>
        Queue states come from the project's own <code>tasks/QUEUE.md</code>. "Implemented (claimed)" means the project says it is done; Studio OS has not run its tests. Tested and Approved are only shown where the item's own text mentions them.
      </div>
      <div className="grid cols-2">
        <div className="card">
          <h3 className="lab-h">Architecture (from the repository)</h3>
          <div className="lab-kv"><span>Stack</span><span>{s.architecture.stack}</span></div>
          <div className="lab-kv"><span>PixiJS</span><span>{s.package.pixi ?? "not found"}</span></div>
          <div className="lab-kv"><span>Three.js</span><span>{s.package.three ?? "not found"}</span></div>
          <div className="lab-kv"><span>Vite</span><span>{s.package.vite ?? "not found"}</span></div>
          <div className="lab-kv"><span>Code modules</span><span>{s.architecture.js_modules.length} files in js/</span></div>
          <div className="lab-kv"><span>World stages</span><span>{s.architecture.stages.length} stage files</span></div>
          <div className="lab-kv"><span>Cast / catalogue</span><span>{s.architecture.cast ?? "?"} / {s.architecture.catalog_entries ?? "?"}</span></div>
          <p className="lab-note" style={{ marginTop: 8 }}>{s.architecture.note}</p>
        </div>
        <div className="card">
          <h3 className="lab-h">Code modules</h3>
          <div className="chip-wrap">{s.architecture.js_modules.map((m) => <code key={m} className="chip">{m}</code>)}</div>
          <h3 className="lab-h" style={{ marginTop: 14 }}>World stages</h3>
          <div className="chip-wrap">{s.architecture.stages.map((m) => <code key={m} className="chip">{m}</code>)}</div>
        </div>
      </div>
      {(s.warnings.length > 0 || s.working_tree_note) && (
        <div className="lab-warn" style={{ marginTop: 14 }}>
          {s.working_tree_note && <div>{s.working_tree_note}</div>}
          {s.warnings.map((w, i) => <div key={i}>{w}</div>)}
        </div>
      )}
    </div>
  );
}

function QueueTab({ items, note }: { items: QueueItem[]; note: string }) {
  const [filter, setFilter] = useState<string>("active");
  const [search, setSearch] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const shown = useMemo(
    () =>
      items.filter((i) => (filter === "all" ? true : filter === "active" ? i.state === "doing" || i.state === "todo" || i.state === "blocked" : i.state === filter)).filter((i) => !search || (i.id + i.title + i.owner).toLowerCase().includes(search.toLowerCase())),
    [items, filter, search]
  );
  return (
    <div>
      <div className="intel-filters">
        <div className="segmented">
          {[["active", "Open"], ["doing", "In progress"], ["done", "Claimed done"], ["all", "All"]].map(([id, l]) => (
            <button key={id} className={filter === id ? "active" : ""} onClick={() => setFilter(id)}>{l}</button>
          ))}
        </div>
        <input placeholder="Search id, text, owner" value={search} onChange={(e) => setSearch(e.target.value)} style={{ maxWidth: 260 }} />
        <span className="muted">{shown.length} of {items.length}</span>
      </div>
      <p className="lab-note" style={{ marginBottom: 8 }}>{note}</p>
      <table className="lab-table">
        <thead><tr><th style={{ width: 60 }}>Id</th><th style={{ width: 170 }}>Status</th><th style={{ width: 130 }}>Owner</th><th>What</th></tr></thead>
        <tbody>
          {shown.map((i) => (
            <tr key={i.id + i.title} className="lab-run" onClick={() => setOpen(open === i.id ? null : i.id)}>
              <td><code>{i.id}</code></td>
              <td>
                <Claim c={i.claim} />
                {i.test_mentioned && <span className="tag">test mentioned</span>}
                {i.approval_mentioned && <span className="tag">approval mentioned</span>}
              </td>
              <td>{i.owner || "n/a"}</td>
              <td>{open === i.id ? i.full : i.title}{i.depends && open === i.id ? <div className="muted">depends on {i.depends}</div> : null}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {shown.length === 0 && <div className="empty-state" style={{ marginTop: 12 }}>Nothing matches.</div>}
    </div>
  );
}

function VisualTab({ s }: { s: NonNullable<ProjectIntel["snapshot"]> }) {
  const v = s.visual;
  return (
    <div>
      <div className="stats-row">
        <div className="stat-card"><div className="label">Registered assets</div><div className="value">{v.manifest_entries ?? "?"}</div><div className="hint">entries in assets/manifest.json</div></div>
        {v.asset_dirs.slice(0, 3).map((d) => (
          <div className="stat-card" key={d.dir}><div className="label">{d.dir}</div><div className="value">{d.entries}</div><div className="hint">items on disk</div></div>
        ))}
      </div>
      <div className="grid cols-2">
        <div className="card">
          <h3 className="lab-h">Asset pipeline missions</h3>
          <p className="lab-note">The existing pipeline ({v.pipeline_tool}) and the image Hub are infrastructure that already works. Studio OS only reads their state files.</p>
          {v.pipeline_missions.length === 0 && <div className="lab-note">No briefs found in art/briefs.</div>}
          {v.pipeline_missions.map((m) => (
            <div className="lab-kv" key={m.name}>
              <span>{m.name}</span>
              <span>{m.has_state ? `${m.approved ?? 0} approved · ${m.rejected ?? 0} rejected · ${m.submitted ?? 0} pending of ${m.pieces ?? "?"}` : "brief only, no state yet"}</span>
            </div>
          ))}
          <p className="lab-note" style={{ marginTop: 8 }}>Raw, processed and approved asset counts per batch are not tracked in a file Studio OS can read yet. Unknown.</p>
        </div>
        <div className="card">
          <h3 className="lab-h">Asset folders</h3>
          {v.asset_dirs.map((d) => (
            <div className="lab-kv" key={d.dir}><span>{d.dir}</span><span>{d.entries}</span></div>
          ))}
          <h3 className="lab-h" style={{ marginTop: 14 }}>Episodes</h3>
          {s.episodes.map((e) => (
            <div className="lab-kv" key={e.name}><span>{e.name}</span><span>{e.has_brief ? "brief" : "no brief"} · {e.has_state_file ? "state file" : "no state file"}</span></div>
          ))}
        </div>
      </div>
    </div>
  );
}

function DevTab({ s }: { s: NonNullable<ProjectIntel["snapshot"]> }) {
  const g = s.git;
  return (
    <div className="grid cols-2">
      <div className="card">
        <h3 className="lab-h">Repository</h3>
        {g.available ? (
          <>
            <div className="lab-kv"><span>Branch</span><span>{g.branch}</span></div>
            <div className="lab-kv"><span>Head</span><span>{g.head}</span></div>
            <div className="lab-kv"><span>Uncommitted paths</span><span>{g.dirty_count}</span></div>
            {g.dirty_sample && g.dirty_sample.length > 0 && <pre className="lab-pre">{g.dirty_sample.join("\n")}</pre>}
            <h3 className="lab-h" style={{ marginTop: 14 }}>Recent commits</h3>
            {g.recent_commits?.map((c) => (
              <div className="lab-kv" key={c.hash}><span><code>{c.hash}</code> {c.date}</span><span style={{ textAlign: "left", fontFamily: "var(--font-ui)", maxWidth: 380 }}>{c.subject}</span></div>
            ))}
          </>
        ) : (
          <div className="lab-note">{g.reason}</div>
        )}
      </div>
      <div className="card">
        <h3 className="lab-h">Build and test</h3>
        <div className="lab-warn" style={{ marginTop: 0 }}>No build or test result is recorded. Studio OS has not run anything in this repository, so build and test status is unknown.</div>
        <h3 className="lab-h" style={{ marginTop: 14 }}>Scripts (listed, not run)</h3>
        {s.validation.map((v) => (
          <div className="lab-kv" key={v.id}><span>{v.id}</span><span>{v.command}</span></div>
        ))}
        <h3 className="lab-h" style={{ marginTop: 14 }}>Tools present</h3>
        <div className="chip-wrap">{s.tools.map((t) => <code className="chip" key={t}>{t}</code>)}</div>
      </div>
    </div>
  );
}

function KnowledgeTab({ intel }: { intel: ProjectIntel }) {
  return (
    <div className="card">
      <h3 className="lab-h">Captured project knowledge</h3>
      <p className="lab-note">Snapshots of the project's own instructions and documents, used as chat context. A stale mark means the source changed or disappeared since capture.</p>
      <table className="lab-table" style={{ marginTop: 8 }}>
        <thead><tr><th>Kind</th><th>Title</th><th>Size</th><th>Captured</th><th /></tr></thead>
        <tbody>
          {intel.context.map((c) => (
            <tr key={c.title}><td>{c.kind}</td><td>{c.title}</td><td>{c.bytes != null ? `${(c.bytes / 1024).toFixed(1)} KB` : ""}</td><td>{c.updated_at}</td><td>{c.stale && <span className="badge" style={{ color: "var(--st-warn)" }}>stale</span>}</td></tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function HistoryTab({ intel }: { intel: ProjectIntel }) {
  return (
    <div className="card">
      <h3 className="lab-h">Studio OS activity on this project</h3>
      {intel.activity.length === 0 && <div className="lab-note">Nothing recorded yet.</div>}
      {intel.activity.map((a, i) => (
        <div className="lab-kv" key={i}>
          <span>{a.at} · {a.actor}</span>
          <span style={{ textAlign: "left", fontFamily: "var(--font-ui)" }}>{a.entity} {a.action}</span>
        </div>
      ))}
    </div>
  );
}
