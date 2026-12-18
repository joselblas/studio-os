import { useState } from "react";
import { api } from "../api";
import { DEPT_MAP } from "../studio/departments";
import type { AgentRun, Bootstrap } from "../types";
import { Icon } from "../components/Icon";

interface Props {
  data: Bootstrap;
  activeRuns: AgentRun[];
  workingAgentIds: Set<string>;
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

const AUTONOMY_LABEL = ["L0 · Suggestions only", "L1 · Assisted, with approval", "L2 · Bounded autonomy", "L3 · Coordinated production"];

export function AgentsView({ data, activeRuns, workingAgentIds, onReload, showToast }: Props) {
  const [expanded, setExpanded] = useState<string | null>(null);

  const runsFor = (agentId: string) =>
    activeRuns.filter((r) => r.agent_id === agentId).slice(0, 6);

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Agents</div>
          <div className="view-subtitle">
            {data.agents.length} agents · {workingAgentIds.size} working ·{" "}
            {data.settings.provider_mode === "live" ? "live provider configured" : "simulation mode"}
          </div>
        </div>
      </div>

      <div className="grid cols-3">
        {data.agents.map((agent) => {
          const working = workingAgentIds.has(agent.id);
          const dept = DEPT_MAP[agent.department];
          const runs = runsFor(agent.id);
          const open = expanded === agent.id;
          return (
            <div className="card" key={agent.id} style={{ borderTop: `3px solid ${agent.color}` }}>
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <span className="agent-avatar" style={{ background: agent.color, width: 38, height: 38, fontSize: 15 }}>
                  {agent.name.slice(0, 1)}
                </span>
                <div style={{ flex: 1 }}>
                  <div style={{ fontWeight: 700, fontSize: 15 }}>{agent.name}</div>
                  <div style={{ fontSize: 12, color: "var(--text-dim)" }}>{agent.role}</div>
                </div>
                <span className={`badge ${working ? "live" : ""}`}>
                  <span className="dot" /> {working ? "working" : agent.status}
                </span>
              </div>

              <div style={{ display: "flex", gap: 6, marginTop: 12, flexWrap: "wrap" }}>
                <span className="badge">{dept?.name ?? agent.department}</span>
                <span className="badge" title={AUTONOMY_LABEL[agent.autonomy_level]}>
                  {AUTONOMY_LABEL[agent.autonomy_level]}
                </span>
                <span className={`badge ${agent.provider === "simulation" ? "sim" : "live"}`}>
                  {agent.provider === "simulation" ? "simulated" : "live"}
                </span>
              </div>

              <div style={{ display: "flex", gap: 8, marginTop: 14 }}>
                <button
                  className="btn primary small"
                  disabled={working}
                  onClick={async () => {
                    try {
                      await api.runAgentTask(agent.id);
                      await onReload();
                      showToast(`${agent.name} is on it`);
                    } catch (e) {
                      showToast(String(e), true);
                    }
                  }}
                >
                  <Icon name="play" size={12} /> {working ? "Working…" : "Run task"}
                </button>
                <button className="btn small" onClick={() => setExpanded(open ? null : agent.id)}>
                  {open ? "Hide runs" : `Runs (${runs.length})`}
                </button>
              </div>

              {open && (
                <div style={{ marginTop: 12 }}>
                  {runs.length === 0 && (
                    <div style={{ color: "var(--text-faint)", fontSize: 12.5 }}>No runs yet.</div>
                  )}
                  {runs.map((r) => (
                    <div className="mini-row" key={r.id}>
                      <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                        <span className={`badge ${r.mode === "live" ? "live" : "sim"}`}>{r.mode}</span>
                        {r.status}
                      </span>
                      <span className="meta">
                        {r.tokens_in != null || r.tokens_out != null
                          ? `${(r.tokens_in ?? 0) + (r.tokens_out ?? 0)} tok`
                          : "—"}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}