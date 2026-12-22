import { useMemo } from "react";
import { api } from "../api";
import type { AgentRun, Bootstrap } from "../types";
import { Icon } from "../components/Icon";

interface Props {
  data: Bootstrap;
  activeRuns: AgentRun[];
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

function fmtTokens(n: number | null): string {
  if (n == null) return "—";
  return n.toLocaleString();
}

function fmtCost(n: number | null, measured: boolean): string {
  if (n == null) return "—";
  return `$${n.toFixed(4)}${measured ? "" : " (est.)"}`;
}

export function ControlRoomView({ data, activeRuns, onReload, showToast }: Props) {
  const stats = useMemo(() => {
    const running = activeRuns.filter((r) => r.status === "running");
    const awaiting = activeRuns.filter((r) => r.status === "awaiting_approval");
    const doneToday = activeRuns.filter((r) => r.status === "done" || r.status === "approved");
    const failed = activeRuns.filter((r) => r.status === "failed");
    const totalTokens = activeRuns.reduce(
      (acc, r) => acc + (r.tokens_in ?? 0) + (r.tokens_out ?? 0),
      0
    );
    const totalCost = activeRuns.reduce((acc, r) => acc + (r.cost_estimate ?? 0), 0);
    const measuredCost = activeRuns.some((r) => r.cost_measured);
    return { running, awaiting, doneToday, failed, totalTokens, totalCost, measuredCost };
  }, [activeRuns]);

  const agentName = (id: string) => data.agents.find((a) => a.id === id)?.name ?? id;
  const projectName = (id: string | null) =>
    id ? data.projects.find((p) => p.id === id)?.name ?? "—" : "—";

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Control Room</div>
          <div className="view-subtitle">Production monitoring for projects, agents and runs</div>
        </div>
      </div>

      <div className="stats-row">
        <div className="stat-card">
          <div className="label">Running now</div>
          <div className="value" style={{ color: stats.running.length ? "var(--green)" : undefined }}>
            {stats.running.length}
          </div>
          <div className="hint">agent tasks in flight</div>
        </div>
        <div className="stat-card">
          <div className="label">Awaiting approval</div>
          <div className="value" style={{ color: stats.awaiting.length ? "var(--accent)" : undefined }}>
            {stats.awaiting.length}
          </div>
          <div className="hint">runs waiting on the director</div>
        </div>
        <div className="stat-card">
          <div className="label">Completed</div>
          <div className="value">{stats.doneToday.length}</div>
          <div className="hint">done or approved runs</div>
        </div>
        <div className="stat-card">
          <div className="label">Failed</div>
          <div className="value" style={{ color: stats.failed.length ? "var(--red)" : undefined }}>
            {stats.failed.length}
          </div>
          <div className="hint">needs attention</div>
        </div>
        <div className="stat-card">
          <div className="label">Tokens used</div>
          <div className="value">{fmtTokens(stats.totalTokens)}</div>
          <div className="hint">{stats.measuredCost ? "measured" : "simulated / estimated — no real spend"}</div>
        </div>
        <div className="stat-card">
          <div className="label">Cost</div>
          <div className="value">{fmtCost(stats.totalCost, stats.measuredCost)}</div>
          <div className="hint">estimate only unless measured</div>
        </div>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1.2fr 1fr", gap: 18, alignItems: "start" }}>
        <div>
          <h3 style={{ fontSize: 14, marginBottom: 10 }}>Run feed</h3>
          <div className="run-feed">
            {activeRuns.length === 0 && (
              <div className="empty-state">
                <div className="big"><Icon name="control" size={28} /></div>
                <div>No agent runs yet. Give an agent a task from the Studio or Agents view.</div>
              </div>
            )}
            {activeRuns.slice(0, 30).map((r) => (
              <div className="run-item" key={r.id}>
                <div className="head">
                  <span className={`badge ${r.mode === "live" ? "live" : "sim"}`}>
                    {r.mode === "live" ? "LIVE" : "SIMULATED"}
                  </span>
                  <strong style={{ fontSize: 13.5 }}>{agentName(r.agent_id)}</strong>
                  <span style={{ color: "var(--text-faint)", fontSize: 12 }}>on {projectName(r.project_id)}</span>
                  <span style={{ marginLeft: "auto" }}>
                    <StatusBadge status={r.status} />
                  </span>
                </div>
                {r.status === "running" && (
                  <div className="progress-bar">
                    <div className="fill" style={{ width: "70%" }} />
                  </div>
                )}
                {r.status === "awaiting_approval" && (
                  <div style={{ display: "flex", gap: 8, marginTop: 8 }}>
                    <button
                      className="btn primary small"
                      onClick={async () => {
                        await api.approveRun(r.id, true);
                        await onReload();
                        showToast("Run approved");
                      }}
                    >
                      <Icon name="check" size={12} /> Approve
                    </button>
                    <button
                      className="btn danger small"
                      onClick={async () => {
                        await api.approveRun(r.id, false);
                        await onReload();
                        showToast("Run rejected");
                      }}
                    >
                      <Icon name="x" size={12} /> Reject
                    </button>
                  </div>
                )}
                {r.output && <div className="output">{r.output}</div>}
                <div style={{ display: "flex", gap: 14, marginTop: 8, fontSize: 11.5, color: "var(--text-faint)" }}>
                  <span>in: {fmtTokens(r.tokens_in)}</span>
                  <span>out: {fmtTokens(r.tokens_out)}</span>
                  <span>cost: {fmtCost(r.cost_estimate, r.cost_measured)}</span>
                  <span>{r.started_at ? r.started_at.slice(11, 16) : "live"}</span>
                </div>
              </div>
            ))}
          </div>
        </div>

        <div>
          <h3 style={{ fontSize: 14, marginBottom: 10 }}>Agent status</h3>
          <div className="card">
            {data.agents.map((a) => {
              const running = activeRuns.some((r) => r.agent_id === a.id && r.status === "running");
              return (
                <div className="mini-row" key={a.id}>
                  <span style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <span className="agent-avatar" style={{ background: a.color, width: 22, height: 22, fontSize: 10 }}>
                      {a.name.slice(0, 1)}
                    </span>
                    <span>
                      {a.name}
                      <span style={{ color: "var(--text-faint)", fontSize: 11 }}> · {a.role}</span>
                    </span>
                  </span>
                  <span className={`badge ${running ? "live" : ""}`}>
                    <span className="dot" /> {running ? "working" : a.status}
                  </span>
                </div>
              );
            })}
          </div>

          <h3 style={{ fontSize: 14, margin: "18px 0 10px" }}>Project health</h3>
          <div className="card">
            {data.projects.map((p) => {
              const tasks = data.tasks.filter((t) => t.project_id === p.id);
              const done = tasks.filter((t) => t.status === "done").length;
              const pct = tasks.length ? Math.round((done / tasks.length) * 100) : 0;
              return (
                <div className="mini-row" key={p.id} style={{ flexDirection: "column", alignItems: "stretch", gap: 6 }}>
                  <div style={{ display: "flex", justifyContent: "space-between" }}>
                    <span style={{ fontWeight: 600, fontSize: 12.5 }}>{p.name}</span>
                    <span className="meta">{p.status}</span>
                  </div>
                  <div className="progress-bar">
                    <div className="fill" style={{ width: `${pct}%`, animation: "none" }} />
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}

function StatusBadge({ status }: { status: string }) {
  const color =
    status === "running" ? "var(--green)"
    : status === "awaiting_approval" ? "var(--accent)"
    : status === "failed" || status === "rejected" ? "var(--red)"
    : status === "done" || status === "approved" ? "var(--text-dim)"
    : "var(--text-dim)";
  return (
    <span className="badge" style={{ color }}>
      <span className="dot" /> {status.replace(/_/g, " ")}
    </span>
  );
}