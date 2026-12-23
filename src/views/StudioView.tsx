import { useEffect, useMemo, useRef } from "react";
import { createStudioScene, StudioSceneHandle } from "../studio/scene";
import { DEPT_MAP } from "../studio/departments";
import type { AgentRun, Bootstrap } from "../types";
import { DOCK_EVENT } from "../studio-context";
import { Icon } from "../components/Icon";

interface Props {
  data: Bootstrap;
  activeRuns: AgentRun[];
  workingAgentIds: Set<string>;
  agentModes?: Record<string, string>;
  agentLabels?: Record<string, string>;
  selectedDept: string | null;
  setSelectedDept: (d: string | null) => void;
  openLab?: () => void;
  enterRoom?: (id: string) => void;
  selectedAgent: string | null;
  setSelectedAgent: (a: string | null) => void;
  /** The small live view: no panels, clicks go straight to the room or the work. */
  compact?: boolean;
  onReload: () => void;
  showToast: (msg: string, error?: boolean) => void;
}

const STATUS_LABEL: Record<string, string> = {
  planning: "Planning",
  active: "Active",
  review: "In review",
  done: "Done",
  paused: "Paused",
};

export function StudioView(props: Props) {
  const { data, workingAgentIds, agentModes, agentLabels, selectedDept, setSelectedDept, selectedAgent, setSelectedAgent } = props;
  const containerRef = useRef<HTMLDivElement>(null);
  const sceneRef = useRef<StudioSceneHandle | null>(null);

  const agentsForScene = useMemo(
    () => data.agents.map((a) => ({ id: a.id, name: a.name, color: a.color, department: a.department, lead_of: a.lead_of ?? null })),
    [data.agents]
  );

  const activeDepartments = useMemo(() => {
    const set = new Set<string>();
    for (const p of data.projects) {
      if (p.status === "active" || p.status === "review") set.add(p.department);
    }
    return [...set];
  }, [data.projects]);

  // Create scene once; update dynamic bits via effects.
  useEffect(() => {
    if (!containerRef.current) return;
    let handle: StudioSceneHandle;
    try {
      handle = createStudioScene(containerRef.current, {
      overview: props.compact,
      agents: agentsForScene,
      activeDepartments,
      onDepartmentClick: (deptId) => {
        if (deptId === "studio") return; // the reception is not a room
        setSelectedDept(deptId);
        if (!props.compact) setSelectedAgent(null);
      },
      onAgentClick: (agentId) => {
        setSelectedAgent(agentId);
        if (!props.compact) setSelectedDept(null);
      },
      });
    } catch {
      return; // no 3D on this machine: the lists beside it say the same in words
    }
    sceneRef.current = handle;
    return () => {
      handle.dispose();
      sceneRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // The small view looks at the room where someone is working, and at the whole floor when several are.
  const busyRooms = props.compact ? [...new Set(data.agents.filter((a) => ["working", "thinking", "inspecting", "reviewing"].includes(agentModes?.[a.id] ?? "")).map((a) => (a.lead_of === "studio" || a.department === "operations" ? "studio" : a.department)))].sort().join() : "";
  useEffect(() => {
    if (props.compact) sceneRef.current?.follow(busyRooms && !busyRooms.includes(",") ? busyRooms : null);
  }, [busyRooms, props.compact]);

  useEffect(() => {
    if (props.compact) return;
    sceneRef.current?.setSelectedDepartment(selectedDept);
    sceneRef.current?.focusDepartment(selectedDept);
  }, [selectedDept, props.compact]);

  useEffect(() => {
    for (const agent of data.agents) {
      sceneRef.current?.setAgentMode(agent.id, agentModes?.[agent.id] ?? (workingAgentIds.has(agent.id) ? "working" : "idle"));
    }
  }, [data.agents, workingAgentIds, agentModes]);

  useEffect(() => {
    for (const agent of data.agents) sceneRef.current?.setAgentLabel(agent.id, agentLabels?.[agent.id] ?? null);
  }, [data.agents, agentLabels]);

  useEffect(() => {
    sceneRef.current?.setActiveDepartments(activeDepartments);
  }, [activeDepartments]);

  const dept = selectedDept ? DEPT_MAP[selectedDept] : null;
  const agent = selectedAgent ? data.agents.find((a) => a.id === selectedAgent) : null;

  const deptProjects = dept ? data.projects.filter((p) => p.department === dept.id) : [];
  const deptAgents = dept ? data.agents.filter((a) => a.department === dept.id) : [];
  const deptTasks = dept
    ? data.tasks.filter((t) => deptProjects.some((p) => p.id === t.project_id))
    : [];

  const runningCount = workingAgentIds.size;
  const activeCount = data.projects.filter((p) => p.status === "active").length;
  const pendingApprovals = data.runs.filter((r) => r.status === "awaiting_approval").length;

  return (
    <div className="studio-wrap">
      <div className="studio-canvas" ref={containerRef} />
      {!props.compact && (<>

      <div className="studio-topbar">
        <div className="studio-stats">
          <div className="stat-chip">
            <b>{activeCount}</b> active projects
          </div>
          <div className="stat-chip">
            <b>{runningCount}</b> agents working
          </div>
          {pendingApprovals > 0 && (
            <div className="stat-chip attn">
              <b style={{ color: "var(--signal-strong)" }}>{pendingApprovals}</b> awaiting approval
            </div>
          )}
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          {selectedDept && (
            <button className="btn small" onClick={() => setSelectedDept(null)}>
              <Icon name="close" size={13} /> Clear focus
            </button>
          )}
        </div>
      </div>

      {agent && (
        <div className="dept-panel">
          <button className="btn ghost small close" onClick={() => setSelectedAgent(null)}>
            <Icon name="close" size={14} />
          </button>
          <h3>
            <span className="agent-avatar" style={{ background: agent.color }}>
              {agent.name.slice(0, 1)}
            </span>
            {agent.name}
          </h3>
          <div style={{ color: "var(--text-dim)", fontSize: 12.5, marginTop: 2 }}>
            {agent.role} · {DEPT_MAP[agent.department]?.name ?? agent.department}
          </div>
          <div style={{ display: "flex", gap: 6, marginTop: 10, flexWrap: "wrap" }}>
            <span className={`badge ${workingAgentIds.has(agent.id) ? "live" : ""}`}>
              <span className="dot" />
              {workingAgentIds.has(agent.id) ? "Working" : agent.status}
            </span>
            <span className="badge">Autonomy L{agent.autonomy_level}</span>
          </div>
          <div className="dept-section">
            <h4>Assigned tasks</h4>
            {data.tasks.filter((t) => t.assigned_agent === agent.id).length === 0 && (
              <div style={{ color: "var(--text-faint)", fontSize: 12.5 }}>No tasks assigned.</div>
            )}
            {data.tasks
              .filter((t) => t.assigned_agent === agent.id)
              .map((t) => (
                <div className="mini-row" key={t.id}>
                  <span>{t.title}</span>
                  <span className="meta">{t.status}</span>
                </div>
              ))}
          </div>
          <div style={{ display: "flex", gap: 8, marginTop: 14 }}>
            <button className="btn primary small" onClick={() => window.dispatchEvent(new CustomEvent(DOCK_EVENT, { detail: `${agent.name}, ` }))}>Ask {agent.name} for something</button>
          </div>
        </div>
      )}

      {dept && !agent && (
        <div className="dept-panel">
          <button className="btn ghost small close" onClick={() => setSelectedDept(null)}>
            <Icon name="close" size={14} />
          </button>
          <h3>
            <span className="dot" style={{ width: 10, height: 10, borderRadius: 5, background: dept.color, display: "inline-block" }} />
            {dept.name}
          </h3>
          {props.enterRoom && (
            <button className="btn primary small" style={{ margin: "8px 0 4px" }} onClick={() => props.enterRoom!(dept.id)}>
              Enter {dept.name}
            </button>
          )}
          <div style={{ color: "var(--text-dim)", fontSize: 12.5 }}>{dept.scope}</div>
          <div className="dept-section">
            <h4>Projects ({deptProjects.length})</h4>
            {deptProjects.length === 0 && (
              <div style={{ color: "var(--text-faint)", fontSize: 12.5 }}>No projects here yet.</div>
            )}
            {deptProjects.map((p) => (
              <div className="mini-row" key={p.id}>
                <span style={{ fontWeight: 600 }}>{p.name}</span>
                <span className="meta">{STATUS_LABEL[p.status] ?? p.status}</span>
              </div>
            ))}
          </div>
          <div className="dept-section">
            <h4>Agents ({deptAgents.length})</h4>
            {deptAgents.map((a) => (
              <div
                className="mini-row"
                key={a.id}
                style={{ cursor: "pointer" }}
                onClick={() => setSelectedAgent(a.id)}
              >
                <span style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <span className="agent-avatar" style={{ background: a.color, width: 22, height: 22, fontSize: 10 }}>
                    {a.name.slice(0, 1)}
                  </span>
                  {a.name}
                </span>
                <span className="meta">{workingAgentIds.has(a.id) ? "working" : a.status}</span>
              </div>
            ))}
          </div>
          <div className="dept-section">
            <h4>Open tasks ({deptTasks.filter((t) => t.status !== "done").length})</h4>
            {deptTasks
              .filter((t) => t.status !== "done")
              .slice(0, 5)
              .map((t) => (
                <div className="mini-row" key={t.id}>
                  <span>{t.title}</span>
                  <span className="meta">{t.status}</span>
                </div>
              ))}
          </div>
        </div>
      )}
      </>)}
    </div>
  );
}