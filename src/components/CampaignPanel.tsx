import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "../api";
import { ProductionFloor, stationState, type Station } from "./campaign/ProductionFloor";
import { PieceCard } from "./campaign/PieceCard";

type Props = { projectId: string | null; projects: { id: string; name: string; department: string }[]; showToast: (m: string, err?: boolean) => void };

const PHASES: { id: string; label: string; floor: string }[] = [
  { id: "inventory", label: "Media inventory", floor: "Inventory" },
  { id: "creative", label: "Creative direction", floor: "Creative" },
  { id: "edit", label: "Editing and motion design", floor: "Editing" },
  { id: "qa", label: "Quality control", floor: "Quality" },
  { id: "copy", label: "Copy and fact check", floor: "Social" },
  { id: "publish", label: "Publication and scheduling", floor: "Publishing" },
];
const AGENT_STYLE: Record<string, { color: string; hair: string }> = {
  Dante: { color: "#e0523a", hair: "#3a2a22" },
  Reel: { color: "#b8402b", hair: "#7a4a22" },
  Coco: { color: "#c4962c", hair: "#2b2b2b" },
};
const STATE_LABEL: Record<string, string> = { pending: "not started", running: "running", review: "waiting for you", approved: "approved", rejected: "rejected", failed: "failed", blocked: "blocked" };
const GATE_TEXT: Record<string, string> = { none: "No approval needed: deterministic step", plan: "You approve the plan", visual: "You review the videos", captions: "You approve each caption", publication: "You approve each publication" };
const LEVEL_LABEL: Record<string, string> = { implemented: "implemented", available: "available, not wired", pending: "pending", guided: "guided only" };

const DOING_RUNNING: Record<string, string> = {
  inventory: "Probing videos with ffprobe, read-only",
  creative: "Drafting the plan from the brief and approved documents",
  edit: "Rendering the pieces",
  qa: "Running ffmpeg checks on the exports",
  copy: "Writing captions and the calendar",
  publish: "Preparing publications",
};

const bytes = (n: number | null | undefined) => (n == null ? "" : n > 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.round(n / 1e6)} MB`);
const when = (t: string) => { const d = new Date(t.replace(" ", "T")); return isNaN(+d) ? t : d.toLocaleString([], { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" }); };

export function FolderPicker({ projectId, selected, onChange, showToast }: { projectId: string; selected: string[]; onChange: (paths: string[]) => void; showToast: (m: string, err?: boolean) => void }) {
  const [list, setList] = useState<any[]>([]);
  const load = useCallback(() => api.mediaFolders(projectId).then(setList).catch(() => setList([])), [projectId]);
  useEffect(() => { void load(); }, [load]);
  const choose = async () => {
    try {
      const r = await pickFolder({ directory: true, multiple: false, title: "Select the folder with the videos" });
      if (typeof r !== "string") return;
      await api.mediaFolderAdd(projectId, r);
      await load();
      if (!selected.includes(r)) onChange([...selected, r]);
    } catch (e) { showToast(String(e), true); }
  };
  return (
    <div className="cmp-folders">
      {list.length === 0 && <div className="cmp-note">No video folders remembered for this project yet.</div>}
      {list.map((f) => (
        <label key={f.path} className="cmp-folder" data-bad={f.available ? "0" : "1"}>
          <input type="checkbox" checked={selected.includes(f.path)} disabled={!f.available} onChange={(e) => onChange(e.target.checked ? [...selected, f.path] : selected.filter((x) => x !== f.path))} />
          <span>
            <strong>{f.name}</strong>
            <span className="cmp-sub">{f.path}</span>
            <span className="cmp-sub">{f.available ? `${f.videos}${f.capped ? "+" : ""} videos · ${bytes(f.bytes)}` : f.problem}</span>
          </span>
          <button type="button" className="btn small" onClick={async (e) => { e.preventDefault(); await api.mediaFolderRemove(projectId, f.path); onChange(selected.filter((x) => x !== f.path)); await load(); }}>Forget</button>
        </label>
      ))}
      <button type="button" className="btn" onClick={choose}>Select video folder</button>
    </div>
  );
}

export function CampaignPanel({ projectId, projects, showToast }: Props) {
  const [list, setList] = useState<any[]>([]);
  const [sel, setSel] = useState<string | null>(null);
  const [d, setD] = useState<any>(null);
  const [openPhase, setOpenPhase] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [newProject, setNewProject] = useState<string>(projectId ?? "");
  const [brief, setBrief] = useState("");
  const [roots, setRoots] = useState<string[]>([]);
  const [revise, setRevise] = useState("");
  const [tz, setTz] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => { if (!newProject) setNewProject(projectId ?? projects.find((p) => p.department === "clients")?.id ?? projects[0]?.id ?? ""); }, [projectId, projects, newProject]);
  // The project's remembered folders are the starting point; nothing is typed.
  useEffect(() => { if (newProject) api.mediaFolders(newProject).then((f) => setRoots(f.filter((x) => x.available).map((x) => x.path))).catch(() => setRoots([])); }, [newProject]);

  const loadList = useCallback(() => api.campaignList(null).then((l) => { setList(l); setSel((s) => s ?? l[0]?.campaign.id ?? null); if (l.length === 0) setCreating(true); }).catch((e) => showToast(String(e), true)), [showToast]);
  const load = useCallback(() => (sel ? api.campaignGet(sel).then(setD).catch((e) => showToast(String(e), true)) : Promise.resolve()), [sel, showToast]);
  useEffect(() => { void loadList(); }, [loadList]);
  useEffect(() => { setD(null); void load(); }, [sel]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const un = [listen("campaign://update", () => { void load(); void loadList(); }), listen("exec://update", () => { void load(); })];
    const t = setInterval(() => { if (!document.hidden && d?.phases?.some((p: any) => p.state === "running")) void load(); }, 4000);
    return () => { clearInterval(t); un.forEach((u) => u.then((f) => f())); };
  }, [load, loadList, d]);

  const act = async (fn: () => Promise<any>, ok?: string) => {
    setBusy(true);
    try { const r = await fn(); if (ok) showToast(ok); if (r?.needs_model_approval) showToast("This needs a model decision: open the Work tab.", true); await load(); await loadList(); return r; }
    catch (e) { showToast(String(e), true); }
    finally { setBusy(false); }
  };

  const c = d?.campaign;
  const phases: any[] = d?.phases ?? [];
  const pieces: any[] = d?.pieces ?? [];
  const project = projects.find((p) => p.id === c?.project_id);

  const stations: Station[] = useMemo(() => PHASES.map((ph) => {
    const p = phases.find((x) => x.phase === ph.id);
    const agent: string = p?.detail?.agent?.name ?? "Dante";
    const st = AGENT_STYLE[agent] ?? AGENT_STYLE.Dante;
    const state = p ? stationState(ph.id, p.state, (p.detail?.blocked_by ?? []).length > 0) : "idle";
    const arts: any[] = p?.artifacts ?? [];
    const doing =
      state === "working" || state === "reviewing" ? DOING_RUNNING[ph.id]
      : state === "waiting" ? (p?.note || "Waiting for your approval")
      : state === "blocked" || state === "failed" ? (p?.note || "Blocked")
      : state === "done" ? (p?.note || "Finished")
      : (p?.detail?.blocked_by ?? []).length ? `Waiting for ${PHASES.find((x) => (p.detail.blocked_by[0] as string).includes(x.id))?.label ?? "an earlier phase"}` : "Starts by itself";
    return { phase: ph.id, label: ph.floor, agent, color: st.color, hair: st.hair, state, doing, delivered: state === "done" && arts.length ? arts[arts.length - 1].label : undefined };
  }), [phases]);

  const tokens = d?.costs ? d.costs.measured_tokens_in + d.costs.measured_tokens_out : 0;
  const needsYou = phases.filter((p) => p.state === "review");
  const autoBusy = phases.some((p) => p.state === "running" || (p.state === "pending" && phases.slice(0, PHASES.findIndex((x) => x.id === p.phase)).every((q) => q.state === "approved") && p.phase !== "publish" && c?.state === "active" && !(p.note ?? "").startsWith("Needs your OK")));
  const uploadNext = phases.find((p) => p.phase === "copy")?.state === "approved" && phases.find((p) => p.phase === "publish")?.state !== "approved";

  const create = async () => {
    if (!newProject || !brief.trim()) return;
    const r = await act(() => api.campaignStart(newProject, brief.trim(), roots), "Campaign created");
    if (r?.id) {
      setSel(r.id); setCreating(false); setBrief("");
      if (r.problem) showToast(r.problem, true); else if (r.inventory_started) showToast("Dante started the inventory");
    }
  };

  return (
    <div className="view cmp">
      <div className="cmp-switch">
        {list.map((x) => (
          <button key={x.campaign.id} className={`btn small ${sel === x.campaign.id && !creating ? "primary" : ""}`} onClick={() => { setSel(x.campaign.id); setCreating(false); }}>{x.campaign.title.slice(0, 44)}</button>
        ))}
        <button className={`btn small ${creating ? "primary" : ""}`} onClick={() => setCreating(true)}>New campaign</button>
      </div>

      {creating && (
        <section className="cmp-new">
          <h3 className="res-h">Tell the producer what you want</h3>
          <select className="input" value={newProject} onChange={(e) => setNewProject(e.target.value)} aria-label="Project">
            {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
          <textarea className="input" rows={4} placeholder="For example: a 2026 audiovisual summary using videos from every campaign of the year, the best moments, six reels for Instagram and Facebook." value={brief} onChange={(e) => setBrief(e.target.value)} />
          {newProject && <FolderPicker projectId={newProject} selected={roots} onChange={setRoots} showToast={showToast} />}
          <p className="cmp-sub">Studio OS already knows the client's approved documents and brand values. As soon as you create the campaign Studio OS runs the whole production by itself and only asks you to confirm or to upload the video.</p>
          <button className="btn primary" disabled={busy || !newProject || !brief.trim()} onClick={create}>Create campaign and start</button>
        </section>
      )}

      {!creating && c && (
        <>
          <header className="cmp-head">
            <div>
              <h2>{c.title}</h2>
              <p className="cmp-sub">{project?.name ?? "No project"} · {pieces.length} piece{pieces.length === 1 ? "" : "s"} · <b>{c.state}</b></p>
              {c.brief && <p className="cmp-brief">{c.brief}</p>}
            </div>
            <div className="cmp-head-side">
              <div className="cmp-stat"><b>{tokens ? tokens.toLocaleString() : "0"}</b><span>tokens measured (AI)</span></div>
              <div className="cmp-stat"><b>{d?.costs ? `${(d.costs.wall_ms / 1000).toFixed(1)} s` : ""}</b><span>time recorded</span></div>
              {c.state === "active" ? <button className="btn small" onClick={() => act(() => api.campaignSetState(c.id, "paused"), "Paused. Nothing is lost.")}>Pause</button>
                : c.state === "paused" ? <button className="btn small primary" onClick={() => act(() => api.campaignSetState(c.id, "active"), "Resumed")}>Resume</button> : null}
            </div>
          </header>

          {c.state === "active" && (
            <p className="cmp-auto" role="status" data-live={autoBusy ? "1" : "0"}>
              <b>Autopilot</b> {autoBusy ? "is working on this campaign by itself." : needsYou.length || uploadNext ? "is waiting for you." : "is idle."} It stops only to ask you to confirm the plan, review the videos, approve captions, and to upload to Meta.
            </p>
          )}
          {(needsYou.length > 0 || uploadNext) && <div className="cmp-attention" role="status">Needs you: {[...needsYou.map((p) => PHASES.find((x) => x.id === p.phase)?.label), ...(uploadNext ? ["Upload to Meta Business Suite when you are ready"] : [])].join(", ")}</div>}
          {phases.filter((p) => p.state === "failed").map((p) => <div key={p.phase} className="cmp-attention" data-tone="bad" role="alert">{PHASES.find((x) => x.id === p.phase)?.label} stopped: {p.note}</div>)}

          <h3 className="res-h">In production</h3>
          <ProductionFloor stations={stations} onOpen={(ph) => { setOpenPhase(ph); document.getElementById("cmp-pipeline")?.scrollIntoView({ block: "start" }); }} />

          <h3 className="res-h" id="cmp-pipeline">Pipeline</h3>
          <div className="cmp-pipeline">
            {PHASES.map((ph, i) => {
              const p = phases.find((x) => x.phase === ph.id);
              if (!p) return null;
              const isOpen = openPhase === ph.id;
              const rows = (d?.costs?.rows ?? []).filter((r: any) => r.phase === ph.id);
              return (
                <div key={ph.id} className="cmp-phase" data-state={p.state} data-open={isOpen ? "1" : "0"}>
                  <button className="cmp-phase-head" aria-expanded={isOpen} onClick={() => setOpenPhase(isOpen ? null : ph.id)}>
                    <span className="cmp-phase-n">{i + 1}</span>
                    <span className="cmp-phase-title">{ph.label}</span>
                    <span className="cmp-phase-agent">{p.detail?.agent?.name}</span>
                    <span className="cmp-phase-state">{STATE_LABEL[p.state] ?? p.state}{p.attempt > 1 ? ` · attempt ${p.attempt}` : ""}</span>
                  </button>
                  {isOpen && (
                    <div className="cmp-phase-body">
                      {p.note && <p>{p.note}</p>}
                      <dl>
                        <dt>Responsible</dt><dd>{p.detail?.agent?.name}</dd>
                        <dt>Inputs</dt><dd>{(p.detail?.inputs ?? []).join(" · ")}</dd>
                        <dt>Approval</dt><dd>{GATE_TEXT[p.gate] ?? p.gate}</dd>
                        {(p.detail?.blocked_by ?? []).length > 0 && (<><dt>Blocked by</dt><dd>{p.detail.blocked_by.join(" · ")}</dd></>)}
                        <dt>Deliverables</dt>
                        <dd>{(p.artifacts ?? []).length === 0 ? "none yet" : (p.artifacts as any[]).map((a, k) => <button key={k} className="btn small" onClick={() => revealItemInDir(a.path).catch((e) => showToast(String(e), true))}>{a.label}</button>)}</dd>
                        {(p.detail?.evidence ?? []).length > 0 && (<><dt>Evidence</dt><dd>{(p.detail.evidence as any[]).map((e, k) => <span key={k} className="cmp-chip" data-tone="idle">{e.label}</span>)}</dd></>)}
                        <dt>Cost</dt><dd>{rows.length === 0 ? "not run yet" : rows.map((r: any) => `${r.executor}: ${r.tokens}${r.wall_ms != null ? `, ${(r.wall_ms / 1000).toFixed(1)} s` : ""}`).join(" · ")}</dd>
                        {(p.history ?? []).length > 0 && (<><dt>Earlier attempts</dt><dd>{(p.history as any[]).map((h) => `#${h.attempt} ${h.state}`).join(" · ")} (kept)</dd></>)}
                      </dl>
                      <div className="cmp-actions">
                        {ph.id !== "publish" && (p.state === "failed" || p.state === "rejected" || (p.state === "pending" && (p.note ?? "").startsWith("Needs your OK")) || (p.state === "approved" && ph.id === "inventory")) && (
                          <button className="btn small" disabled={busy || c.state !== "active" || (p.detail?.blocked_by ?? []).length > 0} onClick={() => act(() => api.campaignRunPhase(c.id, ph.id), `${ph.label} started`)}>{p.state === "failed" || p.state === "rejected" ? "Retry" : p.state === "approved" ? "Run again" : "Run"}</button>
                        )}
                        {p.state === "review" && p.gate !== "none" && p.gate !== "publication" && (
                          <>
                            <button className="btn small primary" disabled={busy} onClick={() => act(() => api.campaignReviewPhase(c.id, ph.id, "approved"), "Approved")}>Approve</button>
                            <button className="btn small" disabled={busy} onClick={() => act(() => api.campaignReviewPhase(c.id, ph.id, "rejected", "Rejected from the campaign"), "Rejected")}>Reject</button>
                          </>
                        )}
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>

          <h3 className="res-h">Media</h3>
          <div className="cmp-folders">
            {(d?.folders ?? []).map((f: any) => (
              <div key={f.path} className="cmp-folder" data-bad={f.available ? "0" : "1"}>
                <span><strong>{f.name}</strong><span className="cmp-sub">{f.path}</span><span className="cmp-sub">{f.available ? `${f.videos} videos · ${bytes(f.bytes)}` : f.problem}</span></span>
              </div>
            ))}
            {(d?.folders ?? []).length === 0 && <div className="cmp-note">This campaign has no video folder yet.</div>}
            {c.project_id && (
              <button className="btn small" onClick={async () => {
                try {
                  const r = await pickFolder({ directory: true, multiple: false, title: "Add a folder of videos" });
                  if (typeof r !== "string") return;
                  await api.mediaFolderAdd(c.project_id, r);
                  await act(() => api.campaignSetConfig(c.id, { media_roots: [...(d.folders ?? []).map((f: any) => f.path), r] }), "Folder added. Run the inventory again to include it.");
                } catch (e) { showToast(String(e), true); }
              }}>Add a folder</button>
            )}
          </div>
          {d?.inventory && <p className="cmp-sub">Technical inventory: {d.inventory.files_found} videos, {Math.round((d.inventory.total_seconds ?? 0) / 60)} min. Not watched, not transcribed.</p>}
          <div className="cmp-actions">
            <button className="btn small" disabled={busy} onClick={async () => {
              try {
                const r = await pickFolder({ directory: true, multiple: false, title: "Folder with the exported .mp4 files (one per piece)" });
                if (typeof r === "string") await act(() => api.campaignAttachExports(c.id, r), "Exports attached");
              } catch (e) { showToast(String(e), true); }
            }}>Attach exports made elsewhere</button>
          </div>

          <h3 className="res-h">Pieces</h3>
          {pieces.length === 0 && <div className="empty">No pieces yet. They appear when you approve the creative plan, or attach exports.</div>}
          {pieces.length > 0 && <input className="input" placeholder="Time zone shown by Meta when you schedule (never assumed), for example Europe/Madrid" value={tz} onChange={(e) => setTz(e.target.value)} />}
          <div className="cmp-pieces">
            {pieces.map((p) => <PieceCard key={p.id} piece={p} busy={busy} act={act} tz={tz} showToast={showToast} />)}
          </div>
          {pieces.length > 0 && (
            <div className="cmp-actions">
              <input className="input" style={{ flex: 1 }} placeholder='Ask for a change: "El segundo vídeo empieza demasiado lento..."' value={revise} onChange={(e) => setRevise(e.target.value)} />
              <button className="btn small" disabled={busy || !revise.trim()} onClick={async () => { const r = await act(() => api.campaignRevise(c.id, revise.trim())); if (r) { showToast(`Revision recorded on piece ${r.piece} only (spec v${r.new_spec_version})`); setRevise(""); } }}>Request revision</button>
            </div>
          )}

          <h3 className="res-h">Activity</h3>
          <ol className="cmp-activity">
            {(d?.activity ?? []).map((a: any, i: number) => <li key={i}><time>{when(a.at)}</time><b>{a.who}</b><span>{a.text}</span></li>)}
          </ol>

          <details className="cmp-caps">
            <summary>What works and what does not</summary>
            <table className="res-table"><tbody>
              {(d?.capabilities ?? []).map((k: any) => <tr key={k.name}><td>{k.name}</td><td><strong>{LEVEL_LABEL[k.level] ?? k.level}</strong></td><td>{k.detail}</td></tr>)}
            </tbody></table>
            <p className="cmp-sub">{d?.costs?.note}</p>
          </details>
        </>
      )}
    </div>
  );
}
