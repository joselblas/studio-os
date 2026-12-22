import { useState } from "react";
import { api } from "../api";
import type { useOffice } from "../office";

const MODES: [string, string, string][] = [
  ["turbo", "Turbo", "Strong executors for hard work. Billed ones only if you allowed them."],
  ["economy", "Economy", "Local and free resources only."],
  ["quality", "Quality", "The strongest proven executor, also for medium work."],
];

// Three states only: the office is discovering, ready, or needs one decision. Details stay folded.
export function OfficeReadiness({ office, showToast }: { office: ReturnType<typeof useOffice>; showToast: (m: string, e?: boolean) => void }) {
  const { snap, mode } = office;
  const [open, setOpen] = useState(false);
  if (!snap) return <div className="office-bar office-discovering"><span className="office-dot" /> <strong>Nora</strong> is waking up the studio.</div>;
  const cls = snap.phase === "ready" ? "office-ready" : snap.phase === "action_required" ? "office-action" : "office-discovering";
  const label = snap.phase === "ready" ? "READY" : snap.phase === "action_required" ? "ACTION REQUIRED" : "DISCOVERING";
  const running = snap.steps.filter((s) => s.state === "running").map((s) => s.label);
  const allow = async (id: string, allowIt: boolean) => {
    try { await api.officeAllowExecutor(id, allowIt); showToast(allowIt ? "Allowed. Atlas is running one test question." : "Revoked."); } catch (e) { showToast(String(e), true); }
  };
  return (
    <div className={`office-bar ${cls}`}>
      <div className="office-line">
        <span className="office-dot" />
        <span className="office-label">{label}</span>
        <span className="office-msg">{snap.phase === "discovering" ? (running[0] ?? snap.message) : snap.message}</span>
        <span className="office-spacer" />
        {snap.phase !== "discovering" && (
          <>
            <span className="office-modes" role="group" aria-label="Routing mode">
              {MODES.map(([id, name, hint]) => (
                <button key={id} className={`office-mode ${mode === id ? "on" : ""}`} title={hint} onClick={() => api.officeSetMode(id).then(() => office.refresh())}>{name}</button>
              ))}
            </span>
            <button className="btn ghost small" onClick={() => setOpen(!open)}>{open ? "Hide details" : `Details (${snap.steps.length})`}</button>
            <button className="btn ghost small" onClick={() => api.officeRediscover()}>Check again</button>
          </>
        )}
      </div>
      {snap.phase !== "discovering" && snap.actions.length > 0 && (
        <div className="office-actions">
          <div className="muted">Allowed executors are used only for tasks that need them, with tools off. Client material always asks you first.</div>
          {snap.actions.map((a) => (
            <div key={a.id} className="office-action-row">
              <span>{a.detail}</span>
              <button className="btn primary small" onClick={() => allow(a.executor ?? a.id, true)}>{a.label}</button>
            </div>
          ))}
        </div>
      )}
      {snap.phase !== "discovering" && snap.limitations.length > 0 && (
        <ul className="office-limits">{snap.limitations.map((l) => <li key={l.id}>{l.text}</li>)}</ul>
      )}
      {open && (
        <table className="res-table office-steps">
          <thead><tr><th>Who</th><th>Check</th><th>Result</th></tr></thead>
          <tbody>{snap.steps.map((s) => <tr key={s.id}><td>{s.agent}</td><td>{s.label}</td><td><span className={`office-chip office-${s.state}`}>{s.state}</span> {s.detail}</td></tr>)}</tbody>
        </table>
      )}
    </div>
  );
}
