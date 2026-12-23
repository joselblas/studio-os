import { useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Character, elapsed, stageText } from "../vendor/ai-core-ui";
import { modeOf } from "../vendor/ai-core-ui/work";
import { api } from "../api";
import { isLatest, newest, toJob, useStudio, type Exec } from "../studio-context";
import { Markdown } from "./Markdown";
import { Shot } from "./Shot";
import { useNow } from "./useNow";

const LONG = 1400;

/** Only what the person should look at. A clean check says nothing. */
function doubts(e: Exec): string[] {
  const v = e.validation ?? {};
  return [
    v.truncated ? `It may be cut off: ${v.truncated}.` : "",
    v.missing_sections?.length ? `Missing: ${v.missing_sections.join(", ")}.` : "",
    v.unsupported_count ? `Check these figures, they are not in your documents: ${(v.unsupported_numbers ?? []).slice(0, 8).join(", ")}.` : "",
    ...(v.checks ?? []).filter((c) => !c.ok).map((c) => `${c.name}: ${c.detail}.`),
  ].filter(Boolean);
}

/** One piece of work from start to finish: who is on it, then the piece itself, then two buttons. */
export function JobCard({ id, expanded, others }: { id: string; expanded?: boolean; others?: string[] }) {
  const { execs, data, toast, reloadExecs } = useStudio();
  const e = newest(execs, id, others);
  const now = useNow(!!e && (e.state === "running" || e.state === "received"));
  const [all, setAll] = useState(!!expanded);
  const [steps, setSteps] = useState(false);
  const [change, setChange] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  if (!e) return <div className="job-card" data-state="loading">Loading this work…</div>;

  const job = toJob(e, data.agents);
  if (!isLatest(execs, e)) return <div className="job-old"><b>{job.agent.name}</b>, {job.title}. There is a newer version below. <button onClick={() => setAll(!all)}>{all ? "Hide this one" : "See this one"}</button>{all && <div className="job-piece"><Markdown text={e.deliverable} /></div>}</div>;
  const live = job.state === "running" || job.state === "queued";
  const run = async (f: () => Promise<any>, ok?: string) => {
    setBusy(true);
    try {
      const r = await f();
      if (r?.needs_model_approval) toast(r.needs_model_approval.why, true);
      else if (ok) toast(ok);
      reloadExecs();
      return true;
    } catch (err) {
      toast(String(err), true);
      return false;
    } finally {
      setBusy(false);
    }
  };
  const sendChange = async () => {
    const note = change?.trim();
    if (note && (await run(() => api.execRevise(e.id, note)))) setChange(null);
  };
  const long = e.deliverable.length > LONG;
  const worry = job.state === "review" ? doubts(e) : [];
  const patch = e.evidence?.find((x) => x.label === "Patch")?.path;
  const versions = (() => { let n = 1, cur: Exec | undefined = e; while (cur?.plan?.revises && n < 30) { cur = execs.find((x) => x.id === cur!.plan.revises); n++; } return n; })();

  return (
    <article className="job-card" data-state={job.state} aria-label={`${job.agent.name}: ${job.title}`}>
      <header>
        <Character id={job.agent.id} color={job.agent.color} mode={modeOf(job)} size={3} />
        <div className="job-head">
          <strong>{job.title}</strong>
          <span aria-live="polite"><b>{job.agent.name}</b> · {stageText(job)}{live ? ` · ${elapsed(job.startedAt, now)}` : ""}{versions > 1 ? ` · version ${versions}` : ""}</span>
        </div>
        {live && <button className="btn small" onClick={() => run(() => api.execCancel(e.id))}>Stop</button>}
        {(job.state === "failed" || job.state === "stopped") && <button className="btn small" disabled={busy} onClick={() => run(() => api.execRetry(e.id))}>Try again</button>}
      </header>

      {live && <div className="job-progress" aria-hidden="true"><i /></div>}
      {job.state === "failed" && <p className="job-problem">{e.error}</p>}
      {worry.length > 0 && <ul className="job-doubts">{worry.map((w) => <li key={w}>{w}</li>)}</ul>}

      {!live && e.deliverable && job.state !== "discarded" && (
        <>
          <div className={`job-piece ${long && !all ? "cut" : ""}`}><Markdown text={e.deliverable} /></div>
          {long && <button className="btn ghost small" onClick={() => setAll(!all)}>{all ? "Show less" : "Show all"}</button>}
          {e.evidence?.filter((x) => x.kind === "screenshot" && x.path).map((x) => <Shot key={x.path} path={x.path!} />)}
        </>
      )}

      {change !== null && (
        <form className="job-change" onSubmit={(ev) => { ev.preventDefault(); void sendChange(); }}>
          <input autoFocus value={change} onChange={(ev) => setChange(ev.target.value)} placeholder="Shorter, warmer, in Spanish…" aria-label="What should change?" onKeyDown={(ev) => ev.key === "Escape" && setChange(null)} />
          <button className="btn primary small" disabled={busy || !change.trim()}>Make a new version</button>
        </form>
      )}

      {!live && (
        <footer>
          {job.state === "review" && <button className="btn primary small" disabled={busy} onClick={() => run(() => api.execReview(e.id, "approved", null), "Kept. Nothing was sent or published.")}>Keep it</button>}
          {(job.state === "review" || job.state === "done") && change === null && <button className="btn small" onClick={() => setChange("")}>Change something</button>}
          {e.deliverable && job.state !== "discarded" && <button className="btn small" onClick={() => navigator.clipboard.writeText(e.deliverable).then(() => toast("Copied"), () => toast("Could not copy", true))}>Copy</button>}
          {patch && <button className="btn small" onClick={() => revealItemInDir(patch).catch((err) => toast(String(err), true))}>Show the patch</button>}
          {job.state === "review" && <button className="btn ghost small" disabled={busy} onClick={() => run(() => api.execReview(e.id, "rejected", null))}>Discard</button>}
          <button className="btn ghost small job-how" onClick={() => setSteps(!steps)} aria-expanded={steps}>{steps ? "Hide details" : "Details"}</button>
        </footer>
      )}
      {steps && !live && (
        <div className="job-steps">
          <p>{e.model_ref ? `Written with ${e.model_ref}.` : "Done with tools only, no model."} {e.plan?.model_reason ?? ""} {e.usage_source === "measured" ? `${(e.tokens_in ?? 0).toLocaleString()} tokens in, ${(e.tokens_out ?? 0).toLocaleString()} out (measured).` : ""}{e.wall_ms != null ? ` ${Math.round(e.wall_ms / 1000)} s.` : ""}</p>
          <ol>{e.steps.map((s, i) => <li key={i}><b>{s.stage}</b> {s.detail}</li>)}</ol>
        </div>
      )}
    </article>
  );
}

/** A job opened from the floor or the lists. */
export function JobSheet({ id, onClose }: { id: string; onClose: () => void }) {
  return (
    <div className="sheet-back" onClick={onClose}>
      <aside className="sheet" role="dialog" aria-modal="true" aria-label="Work" onClick={(e) => e.stopPropagation()} onKeyDown={(e) => e.key === "Escape" && onClose()}>
        <button className="btn ghost small sheet-close" autoFocus onClick={onClose}>Close</button>
        <JobCard id={id} expanded />
      </aside>
    </div>
  );
}
