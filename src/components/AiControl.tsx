import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { MemoryPanel } from "./MemoryPanel";

/* eslint-disable @typescript-eslint/no-explicit-any */

// AI Lab control tab. Rooms consume these services; provider and model setup is not duplicated per room.
export function AiControl({ showToast }: { showToast: (m: string, e?: boolean) => void }) {
  const [d, setD] = useState<any>(null);
  const load = useCallback(() => {
    api.aiControl().then(setD).catch((e) => showToast(String(e), true));
  }, [showToast]);
  useEffect(load, [load]);

  const toggle = async (key: string, on: boolean) => {
    await api.updateSetting(key, on ? "1" : "0").catch((e) => showToast(String(e), true));
    load();
  };

  if (!d) return <div className="intel-loading">Loading routing data...</div>;

  return (
    <div className="view">
      <div className="evidence-legend">
        <span className="eyebrow">One routing core</span>
        Every room chat goes through the same router. Models come from the Lab registry and are ranked by Lab benchmark scores. Nothing here is configured per room.
      </div>

      <h3 className="aic-h">Routing policy</h3>
      <div className="aic-policy">
        <label>
          <input type="checkbox" checked={d.policy.auto_remote} onChange={(e) => toggle("chat_auto_remote", e.target.checked)} />
          <span><b>Let Auto use remote models.</b> Off by default: a remote model receives the project context, so it is only used when you pick it yourself.</span>
        </label>
        <label>
          <input type="checkbox" checked={d.policy.allow_paid} onChange={(e) => toggle("chat_allow_paid", e.target.checked)} />
          <span><b>Allow paid models.</b> Off by default. Chat never switches to a paid model on its own.</span>
        </label>
        <p className="muted">Eligible today: {d.eligible.length} model(s) with a successful check and benchmark evidence. Models without Lab runs are only used when you choose them.</p>
      </div>

      <MemoryPanel />

      <h3 className="aic-h">Providers</h3>
      <table className="aic-table">
        <thead><tr><th>Provider</th><th>Where</th><th>Models</th><th>Usable</th><th>Proven</th><th>Last check</th></tr></thead>
        <tbody>
          {d.providers.map((p: any) => (
            <tr key={p.provider}>
              <td>{p.provider}</td><td>{p.locality}</td><td>{p.models}</td><td>{p.usable}</td><td>{p.proven}</td>
              <td className="muted">{p.checked_at ?? "never"}</td>
            </tr>
          ))}
          {d.providers.length === 0 && <tr><td colSpan={6} className="muted">No providers registered. Run discovery in the Lab tab.</td></tr>}
        </tbody>
      </table>
      <p className="muted">Usable means listed or available and not blocked. Proven means at least one successful call.</p>

      <h3 className="aic-h">Eligible for Auto, best first</h3>
      <table className="aic-table">
        <thead><tr><th>Model</th><th>Where</th><th>Cost</th><th>Lab score</th><th>Scored runs</th></tr></thead>
        <tbody>
          {d.eligible.map((m: any) => (
            <tr key={m.model}>
              <td><code>{m.model}</code></td><td>{m.locality}</td><td>{m.free ? "free" : "paid"}</td>
              <td>{m.mean_score != null ? m.mean_score.toFixed(0) : "n/a"}</td><td>{m.scored_runs}</td>
            </tr>
          ))}
        </tbody>
      </table>

      <h3 className="aic-h">Measured chat usage</h3>
      <table className="aic-table">
        <thead><tr><th>Model</th><th>Answers</th><th>With measured usage</th><th>Tokens in / out</th><th>Failed</th><th>Avg time</th></tr></thead>
        <tbody>
          {d.usage.map((u: any) => (
            <tr key={u.model}>
              <td><code>{u.model}</code></td><td>{u.answers}</td><td>{u.measured}</td>
              <td>{u.measured ? `${u.tokens_in} / ${u.tokens_out}` : "unavailable"}</td><td>{u.failed}</td>
              <td>{u.avg_wall_ms ? `${(u.avg_wall_ms / 1000).toFixed(1)} s` : "n/a"}</td>
            </tr>
          ))}
          {d.usage.length === 0 && <tr><td colSpan={6} className="muted">No chat answers yet.</td></tr>}
        </tbody>
      </table>
      <p className="muted">Tokens are only summed over answers where the provider reported usage. Cost is not shown: chat only uses free or local models unless you allow paid ones above.</p>

      <h3 className="aic-h">Recent routing decisions</h3>
      <table className="aic-table">
        <thead><tr><th>When</th><th>Asked in</th><th>Owner</th><th>Agent</th><th>Intent</th><th>Model</th><th>Result</th></tr></thead>
        <tbody>
          {d.recent.map((r: any, i: number) => (
            <tr key={i}>
              <td className="muted">{r.at}</td><td>{r.room}</td><td>{r.owner ?? "n/a"}</td><td>{r.agent ?? "n/a"}</td>
              <td>{r.intent ?? "n/a"}</td><td><code>{r.model ?? "none"}</code></td><td>{r.status}</td>
            </tr>
          ))}
          {d.recent.length === 0 && <tr><td colSpan={7} className="muted">Nothing routed yet.</td></tr>}
        </tbody>
      </table>
      <p className="muted">Skills and workflows: no registry exists yet, so routing never selects one.</p>
    </div>
  );
}
