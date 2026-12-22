import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import type { Bootstrap } from "../types";
import { MemoryPanel } from "../components/MemoryPanel";

type Overview = {
  machines: { name: string; role: string; address: string; this_machine: boolean; status: string; detail: string; checked_at?: string | null }[];
  executors: { id: string; name: string; level: string; last_test: string | null; test_result: string | null; evidence: string; runs: number; tokens_in: number; tokens_out: number; can_run: string[]; where: string; billing: string }[];
  providers: { provider: string; locality: string; models: number; available: number; free: number; seen_working: number }[];
  tools: { id: string; name: string; kind: string; level: string; evidence: string }[];
  running: { id: string; title: string; agent: string | null; department: string; state: string; since: string | null; model: string | null }[];
  workload: Record<string, number>;
  checked_at: string;
};

const WORK_LABEL: Record<string, string> = {
  executions_running: "Specialist runs in progress",
  executions_awaiting_review: "Deliverables waiting for review",
  chat_answers_pending: "Chat answers in flight",
  benchmark_runs_running: "Benchmark runs queued or running",
  agent_runs_awaiting_approval: "Agent runs awaiting approval",
  knowledge_pending_review: "Knowledge items pending review",
  executions_total: "Specialist runs recorded",
};

// Real resources only: every row comes from a check made now or from the database.
export function ResourcesView({ data }: { data: Bootstrap }) {
  const [o, setO] = useState<Overview | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const load = () => api.resourcesOverview().then(setO).catch((e) => setErr(String(e)));
  useEffect(() => {
    void load();
    const un = [listen("exec://update", load), listen("studio://data-changed", load)];
    return () => { un.forEach((u) => u.then((f) => f())); };
  }, []);
  if (err) return <div className="empty">Could not read resources: {err}</div>;
  if (!o) return <div className="empty">Checking machines and providers…</div>;
  const busyAgent = new Set(o.running.map((r) => r.agent));
  return (
    <div className="res-view">
      <p className="cap-note">Checked {o.checked_at}. Machines are probed now; models, tools and runs come from the database. Nothing on this page is simulated.</p>
      <h3 className="res-h">Machines</h3>
      <table className="res-table">
        <thead><tr><th>Name</th><th>Role</th><th>Address</th><th>Status</th><th>Detail</th><th>Last check</th></tr></thead>
        <tbody>
          {o.machines.map((m) => (
            <tr key={m.name}><td><strong>{m.name}</strong>{m.this_machine ? " (this Mac)" : ""}</td><td>{m.role}</td><td className="mono">{m.address}</td><td><span className={`cap-level ${m.status === "reachable" ? "cap-tested" : "cap-missing"}`}>{m.status}</span></td><td>{m.detail}</td><td className="mono">{m.checked_at ?? o.checked_at}</td></tr>
          ))}
        </tbody>
      </table>
      <MemoryPanel />
      <h3 className="res-h">Executors</h3>
      <table className="res-table">
        <thead><tr><th>Executor</th><th>Level</th><th>Last test</th><th>Runs in work</th><th>Tokens in / out</th><th>Can run (recorded work, tools off)</th><th>Where and billing</th></tr></thead>
        <tbody>
          {o.executors.map((x) => (
            <tr key={x.id}>
              <td><strong>{x.name}</strong></td>
              <td><span className={`cap-level cap-${x.level}`}>{x.level}</span></td>
              <td className="mono">{x.last_test ? `${x.last_test} (${x.test_result})` : "not tested"}</td>
              <td className="mono">{x.runs}</td>
              <td className="mono">{x.tokens_in} / {x.tokens_out}</td>
              <td>{x.can_run.join("; ")}</td>
              <td>{x.where}. {x.billing}.</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="cap-note">Which executor is used is decided by policy order and your mode, not by benchmark. Tokens are shown only when the CLI reported them.</p>
      <h3 className="res-h">Providers and models</h3>
      <table className="res-table">
        <thead><tr><th>Provider</th><th>Where</th><th>Models</th><th>Available</th><th>Free</th><th>Seen working</th></tr></thead>
        <tbody>{o.providers.map((p, i) => <tr key={i}><td>{p.provider}</td><td>{p.locality}</td><td>{p.models}</td><td>{p.available}</td><td>{p.free}</td><td>{p.seen_working}</td></tr>)}</tbody>
      </table>
      <h3 className="res-h">Agents</h3>
      <table className="res-table">
        <thead><tr><th>Agent</th><th>Role</th><th>Room</th><th>State</th></tr></thead>
        <tbody>
          {data.agents.map((a) => (
            <tr key={a.id}><td><strong>{a.name}</strong></td><td>{a.role}</td><td>{a.department}</td><td>{busyAgent.has(a.name) ? <span className="cap-level cap-available">working</span> : <span className="cap-src">idle</span>}</td></tr>
          ))}
        </tbody>
      </table>
      <h3 className="res-h">Running now</h3>
      {o.running.length === 0 ? <div className="cap-ev">Nothing is running.</div> : (
        <table className="res-table"><thead><tr><th>Work</th><th>Agent</th><th>Room</th><th>Model</th><th>Since</th></tr></thead>
          <tbody>{o.running.map((r) => <tr key={r.id}><td>{r.title}</td><td>{r.agent}</td><td>{r.department}</td><td className="mono">{r.model ?? "tools only"}</td><td>{r.since}</td></tr>)}</tbody></table>
      )}
      <h3 className="res-h">Connected tools</h3>
      <table className="res-table">
        <thead><tr><th>Tool</th><th>Level</th><th>Evidence</th></tr></thead>
        <tbody>{o.tools.map((t) => <tr key={t.id}><td>{t.name}</td><td><span className={`cap-level cap-${t.level}`}>{t.level}</span></td><td>{t.evidence}</td></tr>)}</tbody>
      </table>
      <h3 className="res-h">Workload</h3>
      <table className="res-table">
        <tbody>{Object.entries(o.workload).map(([k, v]) => <tr key={k}><td>{WORK_LABEL[k] ?? k}</td><td className="mono">{v}</td></tr>)}</tbody>
      </table>
    </div>
  );
}
