import { useEffect, useMemo, useState } from "react";
import { DEPT_MAP } from "../studio/departments";
import type { AgentRun, Bootstrap } from "../types";
import { PixelSprite } from "../components/PixelSprite";
import { RoomChat } from "../components/RoomChat";
import { AiControl } from "../components/AiControl";
import { ProjectIntelPanel } from "../components/ProjectIntel";
import { WorkPanel } from "../components/WorkPanel";
import { CampaignPanel } from "../components/CampaignPanel";
import { Capabilities } from "../components/Capabilities";
import { KnowledgeReview } from "../components/KnowledgeReview";
import { ProjectsView } from "./ProjectsView";
import { TasksView } from "./TasksView";
import { AgentsView } from "./AgentsView";
import { ControlRoomView } from "./ControlRoomView";
import { ClientsView } from "./ClientsView";
import { IdeasView } from "./IdeasView";
import { LabView } from "./LabView";
import { WorkspaceView } from "./WorkspaceView";

interface Props {
  room: string;
  data: Bootstrap;
  activeRuns: AgentRun[];
  workingAgentIds: Set<string>;
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

type Tab = "chat" | "campaigns" | "project" | "projects" | "tasks" | "agents" | "activity" | "clients" | "ideas" | "lab" | "control" | "capabilities" | "work" | "sessions";

const SUGGESTIONS: Record<string, string[]> = {
  game: ["What is in progress right now?", "What is pending in visual production?", "Summarise the architecture and where DOM and PixiJS meet", "Propose the next three steps for the queue"],
  video: ["What video work is open?", "Propose a production plan for a short episode"],
  app: ["What should we test before a release?", "Propose a debugging plan for a failing build"],
  design: ["What decisions are recorded for this project?", "Propose a design review checklist"],
  clients: ["Which clients have open work?", "Draft the structure of a proposal"],
  media: ["Propose a content plan for the next two weeks"],
  ai: ["Which model should handle code questions, and why?", "Which providers are reliable right now?", "What does the benchmark data say about local models?"],
};

export function RoomView({ room, data, activeRuns, workingAgentIds, onReload, showToast }: Props) {
  const dept = DEPT_MAP[room];
  const projects = useMemo(() => data.projects.filter((p) => p.department === room), [data.projects, room]);
  const lead = data.agents.find((a) => a.lead_of === room);
  const storeKey = `studio-os.room.${room}.project`;
  const [projectId, setProjectId] = useState<string | null>(null);

  // Remember the project per room; default to the first one so the room opens with context.
  useEffect(() => {
    const saved = localStorage.getItem(storeKey);
    const pick = projects.find((p) => p.id === saved) ?? (saved === "" ? null : projects[0]) ?? null;
    setProjectId(pick ? pick.id : null);
  }, [room, projects, storeKey]);

  const project = projects.find((p) => p.id === projectId) ?? null;
  const hasAdapter = !!project && project.adapter_kind !== "none";

  const tabs: { id: Tab; label: string }[] = useMemo(() => {
    const t: { id: Tab; label: string }[] = [];
    if (room === "ai") t.push({ id: "lab", label: "Lab" }, { id: "control", label: "Routing" }, { id: "capabilities", label: "Capabilities" });
    t.push({ id: "chat", label: "Chat" });
    if (hasAdapter) t.push({ id: "project", label: "Project" });
    if (["game", "clients", "design", "media", "video"].includes(room)) t.push({ id: "work", label: "Work" });
    if (room === "video") t.push({ id: "campaigns", label: "Campaigns" });
    t.push({ id: "projects", label: "Projects" }, { id: "tasks", label: "Tasks" }, { id: "agents", label: "Agents" }, { id: "activity", label: "Activity" });
    if (room === "clients") t.push({ id: "clients", label: "Clients" });
    if (room === "design") t.push({ id: "ideas", label: "Ideas" });
    if (room === "ai") t.push({ id: "sessions", label: "Sessions" });
    return t;
  }, [room, hasAdapter]);

  const [tab, setTab] = useState<Tab>(room === "ai" ? "lab" : "chat");
  useEffect(() => setTab(room === "ai" ? "lab" : "chat"), [room]);

  // Existing views take the whole dataset; scope it to this room so nothing is duplicated or unrelated.
  const scoped: Bootstrap = useMemo(() => {
    const projIds = new Set(projects.map((p) => p.id));
    const agents = data.agents.filter((a) => a.department === room);
    const agentIds = new Set(agents.map((a) => a.id));
    return {
      ...data,
      projects,
      tasks: data.tasks.filter((t) => projIds.has(t.project_id)),
      agents,
      runs: data.runs.filter((r) => agentIds.has(r.agent_id) || (r.project_id != null && projIds.has(r.project_id))),
    };
  }, [data, projects, room]);
  const scopedRuns = useMemo(() => {
    const ids = new Set(scoped.agents.map((a) => a.id));
    return activeRuns.filter((r) => ids.has(r.agent_id) || scoped.runs.some((x) => x.id === r.id));
  }, [activeRuns, scoped]);

  const chatFull = tab === "chat" || tab === "lab" || tab === "sessions";

  return (
    <div className={`room room-${room}`} style={{ ["--room" as string]: dept.color }}>
      <header className="room-head">
        <PixelSprite name={room} color={dept.color} size={40} className="room-sprite" />
        <div className="room-title">
          <h1>{dept.name}</h1>
          <p>{dept.scope}</p>
          {lead && (
            <p className="room-lead">
              <span className="lead-dot" style={{ background: lead.color }} />
              Led by <b>{lead.name}</b>, {lead.role}
              {workingAgentIds.has(lead.id) ? " (working now)" : ""}
            </p>
          )}
        </div>
        <label className="room-project">
          <span className="eyebrow">Project</span>
          <select
            value={projectId ?? ""}
            onChange={(e) => {
              localStorage.setItem(storeKey, e.target.value);
              setProjectId(e.target.value || null);
            }}
          >
            <option value="">Room level (no project)</option>
            {projects.map((p) => (
              <option key={p.id} value={p.id}>{p.name}</option>
            ))}
          </select>
        </label>
      </header>
      <div className="room-tabs" role="tablist">
        {tabs.map((t) => (
          <button key={t.id} role="tab" aria-selected={tab === t.id} className={`room-tab ${tab === t.id ? "active" : ""}`} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      <div className={`room-body ${chatFull ? "full" : ""}`}>
        {tab === "chat" && (
          <RoomChat department={room} projectId={projectId} projectName={project?.name ?? null} suggestions={SUGGESTIONS[room] ?? []} showToast={showToast} onReload={onReload} />
        )}
        {tab === "project" && project && (project.adapter_kind === "folder"
          ? <KnowledgeReview projectId={project.id} folder={project.workspace_path} showToast={showToast} />
          : <div className="view"><ProjectIntelPanel projectId={project.id} showToast={showToast} /></div>)}
        {tab === "campaigns" && <CampaignPanel projectId={projectId} projects={data.projects} showToast={showToast} />}
        {tab === "work" && <WorkPanel department={room} projectId={projectId} showToast={showToast} />}
        {tab === "projects" && <ProjectsView scopeDept={room} data={scoped} onReload={onReload} showToast={showToast} />}
        {tab === "tasks" && <TasksView data={scoped} activeRuns={scopedRuns} onReload={onReload} showToast={showToast} />}
        {tab === "agents" && (
          <AgentsView data={scoped} activeRuns={scopedRuns} workingAgentIds={workingAgentIds} onReload={onReload} showToast={showToast} />
        )}
        {tab === "activity" && <ControlRoomView embedded data={scoped} activeRuns={scopedRuns} onReload={onReload} showToast={showToast} />}
        {tab === "clients" && <ClientsView data={data} onReload={onReload} showToast={showToast} />}
        {tab === "ideas" && <IdeasView data={data} onReload={onReload} showToast={showToast} />}
        {tab === "lab" && <LabView showToast={showToast} />}
        {tab === "control" && <AiControl showToast={showToast} />}
        {tab === "capabilities" && <Capabilities showToast={showToast} />}
        {tab === "sessions" && <WorkspaceView onNavigate={() => {}} />}
      </div>
    </div>
  );
}
