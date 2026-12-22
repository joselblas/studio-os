import { useMemo } from "react";
import { api } from "../api";
import type { AgentRun, Bootstrap } from "../types";
import { Icon } from "../components/Icon";

interface Props {
  data: Bootstrap;
  activeRuns: AgentRun[];
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
  /** Inside a room the room header already names the place. */
  embedded?: boolean;
}

import { costLabel, isDryRun, runModeLabel, tokensLabel, usageTotals } from "../lib/honesty";

/** A missing figure is shown small and quiet, so it never reads as a headline number. */
function Na({ v }: { v: string }) {
  return v === "unavailable" ? <span className="na">unavailable</span> : <>{v}</>;
}

export function ControlRoomView({ data, activeRuns, onReload, showToast, embedded }: Props) {
  const stats = useMemo(() => {
    const running = activeRuns.filter((r) => r.status === "running");
    const awaiting = activeRuns.filter((r) => r.status === "awaiting_approval");
    const doneToday = activeRuns.filter((r) => (r.status === "done" || r.status === "approved") && !isDryRun(r.mode));
    const failed = activeRuns.filter((r) => r.status === "failed");
    const u = usageTotals(activeRuns);
    return { running, awaiting, doneToday, failed, totalTokens: u.tokens, totalCost: u.cost, measuredCost: u.costMeasured, dryRuns: u.dryRuns };
  }, [activeRuns]);

  const agentName = (id: string) => data.agents.find((a) => a.id === id)?.name ?? id;
  const projectName = (id: string | null) =>
    id ? data.projects.find((p) => p.id === id)?.name ?? "—" : "—";

  return (
    <div className="view">
      {!embedded && (
        <div className="view-header">
          <div>
            <div className="view-title">Control Room</div>
            <div className="view-subtitle">Production monitoring for projects, agents and runs</div>
          </div>
        </div>
      )}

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
          <div className="hint">done or approved, dry runs excluded</div>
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
          <div className="value"><Na v={tokensLabel(stats.totalTokens)} /></div>
          <div className="hint">{stats.totalTokens == null ? "no provider-reported usage" : "provider-reported, dry runs excluded"}</div>
        </div>
        <div className="stat-card">
          <div className="label">Cost</div>
          <div className="value"><Na v={costLabel(stats.totalCost, stats.measuredCost)} /></div>
          <div className="hint">{stats.totalCost == null ? "no provider-reported cost" : stats.measuredCost ? "provider-reported" : "estimated, not measured"}</div>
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
                    {runModeLabel(r.mode)}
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
                  <span>in: {tokensLabel(r.tokens_in)}</span>
                  <span>out: {tokensLabel(r.tokens_out)}</span>
                  <span>cost: {costLabel(r.cost_estimate, r.cost_measured)}</span>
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