import { useState } from "react";
import { api } from "../api";
import { useStudio } from "../studio-context";

export interface Needs { model: string; why: string; local_model?: string | null; local_benchmark?: number | null }

const nice = (m: string) => ({ "claude-code/default": "Claude Code", "codex/default": "Codex", "vibe/default": "Mistral Vibe" })[m] ?? m;

/** The one decision a run may need: may this leave the Mac? Two buttons, no settings. */
export function ModelChoice({ needs, onPick }: { needs: Needs; onPick: (model: string) => Promise<void> | void }) {
  const [busy, setBusy] = useState(false);
  const pick = async (m: string) => { setBusy(true); try { await onPick(m); } finally { setBusy(false); } };
  return (
    <div className="choice">
      <p>{needs.why}</p>
      <div>
        <button className="btn primary small" disabled={busy} onClick={() => pick(needs.model)}>Use {nice(needs.model)}</button>
        {needs.local_model && <button className="btn small" disabled={busy} onClick={() => pick(needs.local_model!)}>Stay on this Mac{needs.local_benchmark != null ? ` (scored ${Math.round(needs.local_benchmark)} of 100)` : ""}</button>}
      </div>
    </div>
  );
}

/** Executors the person could allow, as buttons. Allowing one runs a single test question. */
export function AllowExecutors({ only, onAllowed, again, againLabel }: { only?: string; onAllowed?: () => void; again?: () => void; againLabel?: string }) {
  const { office, toast } = useStudio();
  const [allowed, setAllowed] = useState(false);
  const list = (office.snap?.actions ?? []).filter((a) => a.executor && (!only || a.executor === only) && !office.allowed.includes(a.executor));
  const allow = async (id: string) => {
    try {
      await api.officeAllowExecutor(id, true);
      setAllowed(true);
      if (onAllowed) onAllowed();
      else toast("Allowed. Atlas is testing it with one question.");
      office.refresh();
    } catch (e) {
      toast(String(e), true);
    }
  };
  return (
    <div className="choice">
      {list.map((a) => <p key={a.id}>{a.detail}</p>)}
      <div>
        {list.map((a) => <button key={a.id} className="btn primary small" onClick={() => allow(a.executor!)}>{a.label.replace(" for work", "")}</button>)}
        {again && (allowed || list.length === 0 || !onAllowed) && <button className="btn small" onClick={again}>{againLabel ?? "Try again"}</button>}
      </div>
    </div>
  );
}
