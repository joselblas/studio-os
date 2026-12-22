import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "../api";

type Props = { projectId: string | null; projects: { id: string; name: string; department: string }[]; showToast: (m: string, err?: boolean) => void };

export const PHASE_LABEL: Record<string, string> = {
  inventory: "1. Media inventory (technical)",
  creative: "2. Creative direction",
  edit: "3. Editing and motion design",
  qa: "4. Quality control",
  copy: "5. Social copy and fact check",
  publish: "6. Publication (guided Meta)",
};
export const STATE_LABEL: Record<string, string> = {
  pending: "not started", running: "running", review: "waiting for you", approved: "approved", rejected: "rejected", failed: "failed", blocked: "blocked",
};
const CLAIM_LABEL: Record<string, string> = { confirmed: "Confirmed", pending: "Pending confirmation", unverified: "Not verified", not_applicable: "Not applicable" };
const PUB_LABEL: Record<string, string> = {
  not_ready: "not approved", approved: "approved, upload it yourself", approval_stale: "approval outdated (caption or file changed)",
  upload_confirmed: "uploaded (you confirmed)", scheduled: "scheduled (you confirmed)", processing: "Meta is processing it", verified: "verified in Scheduled content",
};
const LEVEL_LABEL: Record<string, string> = { implemented: "implemented", available: "available, not wired", pending: "pending", guided: "guided only" };

function Sheet({ path }: { path: string }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => { api.campaignImage(path).then((b) => setSrc(`data:image/jpeg;base64,${b}`)).catch(() => setSrc(null)); }, [path]);
  return src ? <img src={src} alt="" style={{ maxWidth: "100%", border: "1px solid var(--line, #d8d4c8)" }} /> : null;
}

export function CampaignPanel({ projectId, projects, showToast }: Props) {
  const [list, setList] = useState<any[]>([]);
  const [sel, setSel] = useState<string | null>(null);
  const [d, setD] = useState<any>(null);
  const [title, setTitle] = useState("");
  const [brief, setBrief] = useState("");
  const [root, setRoot] = useState("");
  const [folder, setFolder] = useState("");
  const [revise, setRevise] = useState("");
  const [guide, setGuide] = useState<{ piece: string; platform: string; steps: string[] } | null>(null);
  const [busy, setBusy] = useState(false);
  const [tz, setTz] = useState("");

  const [newProject, setNewProject] = useState<string>(projectId ?? "");
  useEffect(() => { if (!newProject) setNewProject(projectId ?? projects.find((p) => p.department === "clients")?.id ?? projects[0]?.id ?? ""); }, [projectId, projects, newProject]);

  const loadList = useCallback(() => api.campaignList(null).then((l) => { setList(l); setSel((s) => s ?? l[0]?.campaign.id ?? null); }).catch((e) => showToast(String(e), true)), [showToast]);
  const load = useCallback(() => (sel ? api.campaignGet(sel).then((x) => { setD(x); setRoot((r) => r || x.campaign.config.media_root || ""); }).catch((e) => showToast(String(e), true)) : Promise.resolve()), [sel, showToast]);
  useEffect(() => { void loadList(); }, [loadList]);
  useEffect(() => { setD(null); setRoot(""); void load(); }, [sel]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const un = listen("campaign://update", () => { void load(); void loadList(); });
    const t = setInterval(() => { if (d?.phases?.some((p: any) => p.state === "running")) void load(); }, 4000);
    return () => { clearInterval(t); un.then((f) => f()); };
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
  const reviewing = (ph: string) => phases.find((p) => p.phase === ph)?.state === "review";

  return (
    <div className="view">
      <h3 className="res-h">Campaigns</h3>
      <div className="row" style={{ gap: 8, flexWrap: "wrap", marginBottom: 8 }}>
        {list.map((x) => (
          <button key={x.campaign.id} className={`btn small ${sel === x.campaign.id ? "primary" : ""}`} onClick={() => setSel(x.campaign.id)}>{x.campaign.title.slice(0, 48)} ({x.campaign.state})</button>
        ))}
      </div>
      <details open={list.length === 0}>
        <summary>New campaign</summary>
        <select className="input" value={newProject} onChange={(e) => setNewProject(e.target.value)}>
          {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
        </select>
        <input className="input" placeholder="Title" value={title} onChange={(e) => setTitle(e.target.value)} />
        <textarea className="input" rows={3} placeholder="Brief: what the campaign must achieve, number of pieces, platforms" value={brief} onChange={(e) => setBrief(e.target.value)} />
        <input className="input" placeholder="Media folder (where the client's videos are)" value={root} onChange={(e) => setRoot(e.target.value)} />
        <button className="btn primary" disabled={busy || !title.trim() || !newProject} onClick={async () => { const id = await act(() => api.campaignCreate(newProject || null, title.trim(), brief.trim(), root.trim() || null), "Campaign created"); if (id) { setSel(id); setTitle(""); setBrief(""); } }}>Create campaign</button>
      </details>

      {c && (
        <>
          <div className="row" style={{ gap: 8, margin: "12px 0", alignItems: "center", flexWrap: "wrap" }}>
            <strong>{c.title}</strong>
            <span className="mono">{c.state}</span>
            {c.state === "active" ? <button className="btn small" onClick={() => act(() => api.campaignSetState(c.id, "paused"), "Paused. Nothing is lost; resume any time.")}>Pause</button>
              : c.state === "paused" ? <button className="btn small" onClick={() => act(() => api.campaignSetState(c.id, "active"), "Resumed")}>Resume</button> : null}
          </div>
          {c.brief && <p style={{ opacity: 0.8 }}>{c.brief}</p>}
          <div className="row" style={{ gap: 8, margin: "6px 0" }}>
            <input className="input" style={{ flex: 1 }} placeholder="Media folder" value={root} onChange={(e) => setRoot(e.target.value)} />
            <button className="btn small" onClick={() => act(() => api.campaignSetConfig(c.id, { media_root: root.trim() }), "Media folder saved")}>Save folder</button>
          </div>

          <table className="res-table">
            <thead><tr><th>Phase</th><th>State</th><th>Gate</th><th></th></tr></thead>
            <tbody>
              {phases.map((p) => (
                <tr key={p.phase}>
                  <td>{PHASE_LABEL[p.phase]}{p.attempt > 1 ? <span className="mono"> attempt {p.attempt}</span> : null}</td>
                  <td><strong>{STATE_LABEL[p.state] ?? p.state}</strong>{p.note ? <div style={{ opacity: 0.75, fontSize: 12 }}>{p.note}</div> : null}</td>
                  <td>{p.gate === "none" ? "none" : p.gate === "plan" ? "you approve the plan" : p.gate === "visual" ? "you review the videos" : p.gate === "captions" ? "you approve each caption" : "you approve each publication"}</td>
                  <td style={{ whiteSpace: "nowrap" }}>
                    {p.phase !== "publish" && p.state !== "running" && !(p.state === "approved" && p.phase !== "inventory") && p.state !== "review" && (
                      <button className="btn small" disabled={busy || c.state !== "active" || (p.phase === "edit")} onClick={() => act(() => api.campaignRunPhase(c.id, p.phase), `${PHASE_LABEL[p.phase]} started`)}>{p.state === "failed" || p.state === "rejected" ? "Retry" : p.state === "approved" ? "Run again" : "Run"}</button>
                    )}
                    {p.state === "review" && p.gate !== "none" && (
                      <>
                        <button className="btn small primary" disabled={busy} onClick={() => act(() => api.campaignReviewPhase(c.id, p.phase, "approved"), "Approved")}>Approve</button>{" "}
                        <button className="btn small" disabled={busy} onClick={() => act(() => api.campaignReviewPhase(c.id, p.phase, "rejected", "Rejected from the campaign"), "Rejected")}>Reject</button>
                      </>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {d.productora && !d.productora.present.some((t: string) => t === "video.montaje") && (
            <p style={{ opacity: 0.8 }}>Editing needs Productora job types {d.productora.required.join(", ")}. Missing at the moment. If you already have exports, attach them below and the campaign continues with quality control.</p>
          )}
          <div className="row" style={{ gap: 8, margin: "8px 0" }}>
            <input className="input" style={{ flex: 1 }} placeholder="Folder with exported .mp4 files (one per piece, sorted by name)" value={folder} onChange={(e) => setFolder(e.target.value)} />
            <button className="btn small" disabled={busy || !folder.trim()} onClick={() => act(() => api.campaignAttachExports(c.id, folder.trim()), "Exports attached")}>Attach exports</button>
          </div>

          {d.inventory && (
            <details>
              <summary>Technical inventory: {d.inventory.files_found} videos, {Math.round((d.inventory.total_seconds ?? 0) / 60)} min. Not watched, not transcribed.</summary>
              <p>Probed now: {d.inventory.probed_now}. Reused: {d.inventory.reused_from_cache}. Unreadable: {d.inventory.unreadable}. Probable duplicates: {d.inventory.probable_duplicates?.length ?? 0}. Not done: {(d.inventory.not_done ?? []).join("; ")}.</p>
            </details>
          )}

          <h3 className="res-h">Pieces</h3>
          <input className="input" placeholder="Time zone shown by Meta when you schedule (never assumed), for example Europe/Madrid" value={tz} onChange={(e) => setTz(e.target.value)} />
          {pieces.length === 0 && <div className="empty">No pieces yet. They appear when you approve the creative plan, or attach exports.</div>}
          {pieces.map((p) => (
            <div key={p.id} style={{ border: "2px solid var(--ink, #1a1a1a)", padding: 10, margin: "8px 0" }}>
              <strong>{p.position}. {p.title}</strong> <span className="mono">spec v{p.spec_version}</span>
              {p.concept && <p style={{ margin: "4px 0" }}>{p.concept}</p>}
              {p.export_path && (
                <div className="row" style={{ gap: 8, margin: "4px 0" }}>
                  <span className="mono" style={{ fontSize: 11 }}>{p.export_path}</span>
                  <button className="btn small" onClick={() => revealItemInDir(p.export_path).catch((e) => showToast(String(e), true))}>Show in Finder to play it</button>
                </div>
              )}
              {p.qa?.checks && (
                <details>
                  <summary>Technical QA: {p.qa.machine_verdict}</summary>
                  <table className="res-table"><tbody>
                    {p.qa.checks.map((k: any) => <tr key={k.name}><td>{k.name}</td><td>{k.ok === true ? "pass" : k.ok === false ? "FAIL" : "needs a person"}</td><td>{k.detail}</td></tr>)}
                  </tbody></table>
                  {p.qa.frame_sheet && <Sheet path={p.qa.frame_sheet} />}
                </details>
              )}
              <details>
                <summary>Fact registry: {p.unresolved.length === 0 ? "everything resolved" : `${p.unresolved.length} to resolve`}</summary>
                <table className="res-table"><tbody>
                  {p.claims.map((k: any) => (
                    <tr key={k.id}>
                      <td>{k.text}<div style={{ opacity: 0.65, fontSize: 11 }}>{k.source}{k.context ? `: ${k.context}` : ""}</div></td>
                      <td>
                        <select value={k.status} onChange={(e) => act(() => api.campaignClaimSet(p.id, k.id, e.target.value))}>
                          {Object.entries(CLAIM_LABEL).map(([v, l]) => <option key={v} value={v}>{l}</option>)}
                        </select>
                      </td>
                    </tr>
                  ))}
                </tbody></table>
              </details>
              <details>
                <summary>Copy and publication</summary>
                {["instagram", "facebook"].map((pl) => (
                  <div key={pl} style={{ margin: "6px 0" }}>
                    <strong>{pl}</strong>: {PUB_LABEL[p.publication_state?.[pl]] ?? p.publication_state?.[pl]}
                    <textarea className="input" rows={3} defaultValue={p.copy?.[pl] ?? ""} onBlur={(e) => { if (e.target.value !== (p.copy?.[pl] ?? "")) void act(() => api.campaignPieceUpdate(p.id, { copy: { [pl]: e.target.value } })); }} />
                    {(p.publication_blockers?.[pl] ?? []).length > 0 && <div style={{ opacity: 0.75, fontSize: 12 }}>Before approving: {p.publication_blockers[pl].join(" | ")}</div>}
                    <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
                      {p.publication_state?.[pl] !== "approved" && <button className="btn small" disabled={busy} onClick={() => act(() => api.campaignPublication(p.id, pl, "approve"), "Approved for this publication only")}>Approve this publication</button>}
                      <button className="btn small" onClick={async () => setGuide({ piece: p.id, platform: pl, steps: await api.campaignGuide(p.id, pl) })}>Meta guide</button>
                      {p.publication_state?.[pl] === "approved" && <button className="btn small" onClick={() => act(() => api.campaignPublication(p.id, pl, "confirm_upload"))}>I uploaded it</button>}
                      {p.publication_state?.[pl] === "upload_confirmed" && <button className="btn small" disabled={!tz.trim()} title="Write the time zone Meta shows in the field above first" onClick={() => void act(() => api.campaignPublication(p.id, pl, "confirm_scheduled", { date: p.copy?.date, time: p.copy?.time, timezone: tz.trim() }))}>I scheduled it</button>}
                      {["scheduled", "processing"].includes(p.publication_state?.[pl]) && (
                        <>
                          <button className="btn small" onClick={() => act(() => api.campaignPublication(p.id, pl, "report_processing"))}>Meta says Processing</button>
                          <button className="btn small" onClick={() => act(() => api.campaignPublication(p.id, pl, "confirm_verified", { checks: { video: true, caption: true, account: true, date: true, time: true, timezone: true } }), "Verified")}>I checked video, caption, account, date, time and time zone in Scheduled</button>
                        </>
                      )}
                    </div>
                  </div>
                ))}
                {guide && guide.piece === p.id && (
                  <ol>{guide.steps.map((s, i) => <li key={i}>{s}</li>)}</ol>
                )}
              </details>
            </div>
          ))}
          {pieces.length > 0 && (
            <div className="row" style={{ gap: 8 }}>
              <input className="input" style={{ flex: 1 }} placeholder='Ask for a change: "El segundo vídeo empieza demasiado lento..."' value={revise} onChange={(e) => setRevise(e.target.value)} />
              <button className="btn small" disabled={busy || !revise.trim()} onClick={async () => { const r = await act(() => api.campaignRevise(c.id, revise.trim())); if (r) { showToast(`Revision recorded on piece ${r.piece} only (spec v${r.new_spec_version})`); setRevise(""); } }}>Request revision</button>
            </div>
          )}

          <h3 className="res-h">Cost and time</h3>
          <p style={{ opacity: 0.8 }}>{d.costs.note}</p>
          <table className="res-table"><thead><tr><th>Phase</th><th>Executor</th><th>Tokens</th><th>Time</th></tr></thead><tbody>
            {d.costs.rows.map((r: any) => <tr key={r.execution_id}><td>{PHASE_LABEL[r.phase]}</td><td>{r.executor}</td><td>{r.tokens}{r.tokens === "Measured" ? ` (${r.tokens_in ?? 0} in, ${r.tokens_out ?? 0} out)` : ""}</td><td>{r.wall_ms != null ? `${(r.wall_ms / 1000).toFixed(1)} s` : "n/a"}</td></tr>)}
          </tbody></table>

          <h3 className="res-h">What works and what does not</h3>
          <table className="res-table"><tbody>
            {d.capabilities.map((k: any) => <tr key={k.name}><td>{k.name}</td><td><strong>{LEVEL_LABEL[k.level] ?? k.level}</strong></td><td>{k.detail}</td></tr>)}
          </tbody></table>
          {reviewing("creative") && <p style={{ opacity: 0.7 }}>The plan itself is in the Work tab. Approve it here when you agree.</p>}
        </>
      )}
    </div>
  );
}
