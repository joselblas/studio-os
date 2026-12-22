import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import { Markdown } from "./Markdown";

type Step = { stage: string; status: string; detail: string; at: string };
type Exec = {
  id: string;
  department: string;
  agent_name: string | null;
  playbook: string;
  title: string;
  request: string;
  state: string;
  steps: Step[];
  plan: { model?: string; provider?: string; model_reason?: string; warnings?: string[]; complexity?: string };
  deliverable: string;
  evidence: { label: string; kind: string; text?: string; path?: string; command?: string }[];
  validation: { ok?: boolean; truncated?: string | null; missing_sections?: string[]; unsupported_numbers?: string[]; unsupported_count?: number; boundary_flags?: string[]; style_fixed?: string[]; checks?: { name: string; ok: boolean; detail: string }[] };
  review_status: string;
  review_note: string | null;
  model_ref: string | null;
  tokens_in: number | null;
  tokens_out: number | null;
  usage_source: string;
  wall_ms: number | null;
  error: string | null;
  created_at: string;
};
type Playbook = { id: string; title: string; summary: string; needs_input: boolean; blockers: string[] };

const STATE_LABEL: Record<string, string> = {
  received: "Received",
  running: "Running",
  review_requested: "Waiting for your review",
  approved: "Approved",
  rejected: "Rejected",
  failed: "Failed",
};

function Shot({ path }: { path: string }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    api.execScreenshot(path).then((b) => setSrc(`data:image/png;base64,${b}`)).catch(() => setSrc(null));
  }, [path]);
  return src ? <img className="work-shot" src={src} alt="Screenshot evidence" /> : <span className="cap-ev">screenshot not readable</span>;
}

function ExecCard({ e, onReview }: { e: Exec; onReview: (id: string, d: "approved" | "rejected", note: string) => void }) {
  const [open, setOpen] = useState(e.state === "review_requested");
  const [note, setNote] = useState("");
  useEffect(() => { if (e.state === "review_requested") setOpen(true); }, [e.state]);
  const v = e.validation ?? {};
  return (
    <div className={`work-card work-${e.state}`}>
      <button className="work-head" onClick={() => setOpen((o) => !o)}>
        <strong>{e.title}</strong>
        <span className="work-state">{STATE_LABEL[e.state] ?? e.state}</span>
        <span className="cap-src">{e.agent_name} · {e.created_at}</span>
      </button>
      {open && (
        <div className="work-body">
          {e.request && <div className="cap-desc">Request: {e.request}</div>}
          <ol className="work-steps">
            {e.steps.map((s, i) => (
              <li key={i} className={`step-${s.status}`}>
                <span className="step-stage">{s.stage}</span> <span className="step-status">{s.status}</span> <span className="step-detail">{s.detail}</span>
              </li>
            ))}
          </ol>
          <div className="cap-ev">
            Model: {e.model_ref ?? "none (tools only)"}
            {e.plan?.model_reason ? `. ${e.plan.model_reason}` : ""}
            {e.tokens_in != null || e.tokens_out != null ? `. Tokens ${e.tokens_in ?? "?"} in / ${e.tokens_out ?? "?"} out (${e.usage_source})` : e.model_ref ? `. Token usage ${e.usage_source}` : ""}
            {e.wall_ms != null ? `. ${(e.wall_ms / 1000).toFixed(0)} s` : ""}
          </div>
          {(e.plan?.warnings ?? []).map((w, i) => <div key={i} className="work-warn">{w}</div>)}
          {e.error && <div className="work-warn">Failed: {e.error}</div>}
          {e.deliverable && (
            <>
              <div className="work-valid">
                <span className={v.ok ? "cap-level cap-tested" : "cap-level cap-installed"}>{v.ok ? "validation passed" : "validation: check this"}</span>
                {v.truncated && <span className="work-warn">Possibly cut off: {v.truncated}</span>}
                {(v.missing_sections ?? []).length > 0 && <span className="work-warn">Missing sections: {v.missing_sections!.join(", ")}</span>}
                {(v.unsupported_count ?? 0) > 0 && <span className="work-warn">{v.unsupported_count} numbers are not in the sources: {(v.unsupported_numbers ?? []).join(", ")}</span>}
                {(v.boundary_flags ?? []).length > 0 && <span className="work-warn">Advises actions that need your approval and that Studio OS will not take: {v.boundary_flags!.join(" | ")}</span>}
                {(v.style_fixed ?? []).length > 0 && <span className="cap-ev">Style fixed: {v.style_fixed!.join("; ")}</span>}
                {(v.checks ?? []).map((c, i) => <span key={i} className={c.ok ? "cap-ev" : "work-warn"}>{c.ok ? "ok" : "failed"}: {c.name} ({c.detail})</span>)}
              </div>
            </>
          )}
          {e.state === "review_requested" && (
            <div className="work-review">
              <input value={note} onChange={(ev) => setNote(ev.target.value)} placeholder="Optional note" />
              <button className="btn primary small" onClick={() => onReview(e.id, "approved", note)}>Approve deliverable</button>
              <button className="btn ghost small" onClick={() => onReview(e.id, "rejected", note)}>Reject</button>
              <span className="cap-ev">Approving records your decision. Nothing is sent, published, committed or integrated.</span>
            </div>
          )}
          {e.deliverable && (
            <>
              <div className="work-deliverable"><Markdown text={e.deliverable} /></div>
              {e.evidence.filter((x) => x.kind === "screenshot" && x.path).map((x, i) => <Shot key={i} path={x.path!} />)}
            </>
          )}
          {e.review_note && <div className="cap-ev">Review note: {e.review_note}</div>}
        </div>
      )}
    </div>
  );
}

export function WorkPanel({ department, projectId, showToast }: { department: string; projectId: string | null; showToast: (m: string, err?: boolean) => void }) {
  const [playbooks, setPlaybooks] = useState<Playbook[]>([]);
  const [execs, setExecs] = useState<Exec[]>([]);
  const [pb, setPb] = useState<string>("");
  const [request, setRequest] = useState("");
  const [approval, setApproval] = useState<{ model: string; why: string; local_model?: string | null; local_benchmark?: number | null } | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => {
    api.execPlaybooks(department, projectId).then((p) => { setPlaybooks(p); setPb((cur) => cur || p[0]?.id || ""); }).catch(() => {});
    api.execList(department, null).then((l) => setExecs(l as Exec[])).catch(() => {});
  }, [department, projectId]);
  useEffect(() => { load(); }, [load]);
  useEffect(() => {
    const un = listen("exec://update", () => load());
    return () => { un.then((f) => f()); };
  }, [load]);

  const cur = playbooks.find((p) => p.id === pb);
  const start = async (modelOverride?: string) => {
    if (!cur) return;
    setBusy(true);
    try {
      const r = await api.execStart(cur.id, projectId, request, modelOverride);
      if (r.needs_model_approval) setApproval(r.needs_model_approval);
      else { setApproval(null); setRequest(""); load(); }
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setBusy(false);
    }
  };
  const review = async (id: string, d: "approved" | "rejected", note: string) => {
    try { await api.execReview(id, d, note || null); load(); } catch (e) { showToast(String(e), true); }
  };

  return (
    <div className="work-view">
      <p className="cap-note">Delegated work. A specialist runs real tools and a model, records every step, and stops at a deliverable for you to approve or reject. Nothing is sent, published, committed or written to a repository.</p>
      {playbooks.length === 0 ? <div className="empty">No work types are available in this room.</div> : (
        <div className="work-start">
          <select value={pb} onChange={(e) => { setPb(e.target.value); setApproval(null); }}>
            {playbooks.map((p) => <option key={p.id} value={p.id}>{p.title}</option>)}
          </select>
          {cur && <div className="cap-desc">{cur.summary}</div>}
          {cur && cur.id !== "game.hub_status" && <textarea rows={3} value={request} onChange={(e) => setRequest(e.target.value)} placeholder={(cur.needs_input ? "" : "Optional: ") + (cur.id === "web.inspect" ? "https://example.com" : cur.id === "design.skill_review" ? "Name the skill (for example critique or a11y-rules), add a URL or paste the material" : "What should be analysed or drafted?")} />}
          {cur?.blockers.map((b, i) => <div key={i} className="work-warn">{b}</div>)}
          {approval && (
            <div className="work-approval">
              <div>{approval.why}</div>
              <button className="btn primary small" disabled={busy} onClick={() => start(approval.model)}>Run with {approval.model}</button>
              {approval.local_model && <button className="btn small" disabled={busy} onClick={() => start(approval.local_model!)}>Run locally anyway with {approval.local_model} (benchmark {Math.round(approval.local_benchmark ?? 0)})</button>}
              <button className="btn ghost small" onClick={() => setApproval(null)}>Cancel</button>
            </div>
          )}
          <button className="btn primary" disabled={busy || !cur || cur.blockers.length > 0 || (cur.needs_input && !request.trim())} onClick={() => start()}>Start</button>
        </div>
      )}
      <div className="work-list">
        {execs.length === 0 ? <div className="empty">No work yet.</div> : execs.map((e) => <ExecCard key={e.id} e={e} onReview={review} />)}
      </div>
    </div>
  );
}
