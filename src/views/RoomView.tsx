import { useEffect, useMemo, useState } from "react";
import { DEPT_MAP } from "../studio/departments";
import type { AgentRun, Bootstrap } from "../types";
import { Character } from "../vendor/ai-core-ui";
import { useStudio } from "../studio-context";
import { ResourcesView } from "./ResourcesView";
import { OfficeReadiness } from "../components/OfficeReadiness";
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

type Tab = "chat" | "campaigns" | "project" | "projects" | "tasks" | "agents" | "activity" | "clients" | "ideas" | "lab" | "control" | "capabilities" | "work" | "sessions" | "resources";

// Every one of these starts something when sent: they show what can be asked, not questions about the app.
const SUGGESTIONS: Record<string, (project: string | null) => string[]> = {
  game: (p) => [p ? `Continue working on ${p}` : "Create a project in Game Lab called ", "Write a one page pitch for a small game about ", "Give me 10 names for "],
  video: (p) => [p ? `Write the script of a 30 second short about ${p}` : "Write the script of a 30 second short about ", "Prepare a shot list for ", "Give me 5 hooks for a video about "],
  app: (p) => [p ? `Fix in ${p}: ` : "Create a project called  in ~/", "Review the plan for a release and tell me what is missing: ", "Write the release notes for "],
  design: (p) => [p ? `Write the case study outline of ${p}` : "Write a case study outline for ", "Analyse https://", "Prepare a usability test for "],
  clients: (p) => [p ? `Prepare a proposal for ${p}: ` : "Prepare a proposal for ", "Write a short follow-up message for ", "Add a client: "],
  media: (p) => [p ? `Write three Instagram posts for ${p}` : "Write three Instagram posts about ", "Prepare a content plan for two weeks about ", "Give me 10 hashtags for "],
  ai: () => ["Economy mode", "Which model is best for writing, by our own benchmarks?"],
};

export function RoomView({ room, data, activeRuns, workingAgentIds, onReload, showToast }: Props) {
  const { modes, office } = useStudio();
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

  // The few that matter as tabs; the rest one step away.
  const [tabs, more] = useMemo(() => {
    const t: { id: Tab; label: string }[] = [];
    if (room === "clients") t.push({ id: "clients", label: "Clients" });
    if (room === "ai") t.push({ id: "resources", label: "Machines and helpers" });
    t.push({ id: "chat", label: "Chat" });
    if (room === "video") t.push({ id: "campaigns", label: "Campaigns" });
    if (room === "ai") t.push({ id: "lab", label: "Models" });
    t.push({ id: "work", label: "Made here" });
    if (hasAdapter) t.push({ id: "project", label: "Project" });
    const m: { id: Tab; label: string }[] = [{ id: "projects", label: "All projects" }, { id: "tasks", label: "Task board" }, { id: "agents", label: "People" }, { id: "activity", label: "Activity" }];
    if (room === "design") m.unshift({ id: "ideas", label: "Ideas" });
    if (room === "ai") m.unshift({ id: "control", label: "Routing" }, { id: "capabilities", label: "Capabilities" }, { id: "sessions", label: "Sessions" });
    return [t, m];
  }, [room, hasAdapter]);

  const first: Tab = room === "ai" ? "resources" : room === "clients" ? "clients" : "chat";
  const [tab, setTab] = useState<Tab>(first);
  useEffect(() => setTab(first), [first]);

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
        {lead && <Character id={lead.id} color={lead.color} mode={modes[lead.id] ?? "idle"} size={3} label={lead.name} />}
        <div className="room-title">
          <h1>{dept.name}</h1>
          {lead && <p><b>{lead.name}</b> leads this room{workingAgentIds.has(lead.id) ? " and is working now" : ""}</p>}
        </div>
        {projects.length > 0 && (
          <select className="room-project" aria-label="Project" value={projectId ?? ""} onChange={(e) => { localStorage.setItem(storeKey, e.target.value); setProjectId(e.target.value || null); }}>
            <option value="">The whole room</option>
            {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
        )}
      </header>
      <div className="room-tabs">
        <div role="tablist">
          {tabs.map((t) => <button key={t.id} role="tab" aria-selected={tab === t.id} className={`room-tab ${tab === t.id ? "active" : ""}`} onClick={() => setTab(t.id)}>{t.label}</button>)}
        </div>
        <select className="room-more" aria-label="More views" data-on={more.some((m) => m.id === tab) ? "" : undefined} value={more.some((m) => m.id === tab) ? tab : ""} onChange={(e) => setTab(e.target.value as Tab)}>
          <option value="" disabled>More</option>
          {more.map((m) => <option key={m.id} value={m.id}>{m.label}</option>)}
        </select>
      </div>
      <div className={`room-body ${chatFull ? "full" : ""}`}>
        {tab === "chat" && (
          <RoomChat key={`${room}.${projectId}`} department={room} projectId={projectId} placeholder={project ? `Ask for something in ${project.name}…` : `Ask ${lead?.name ?? dept.name} for something…`} suggestions={SUGGESTIONS[room]?.(project?.name ?? null) ?? []} welcome={<><h1>{project?.name ?? dept.name}</h1><p>{dept.scope}</p></>} />
        )}
        {tab === "project" && project && (project.adapter_kind === "folder"
          ? <KnowledgeReview projectId={project.id} folder={project.workspace_path} showToast={showToast} />
          : <div className="view"><ProjectIntelPanel projectId={project.id} showToast={showToast} /></div>)}
        {tab === "campaigns" && <CampaignPanel projectId={projectId} projects={data.projects} showToast={showToast} />}
        {tab === "work" && <WorkPanel department={room} projectId={projectId} />}
        {tab === "projects" && <ProjectsView scopeDept={room} data={scoped} />}
        {tab === "tasks" && <TasksView data={scoped} activeRuns={scopedRuns} onReload={onReload} showToast={showToast} />}
        {tab === "agents" && (
          <AgentsView data={scoped} activeRuns={scopedRuns} workingAgentIds={workingAgentIds} />
        )}
        {tab === "activity" && <ControlRoomView embedded data={scoped} activeRuns={scopedRuns} onReload={onReload} showToast={showToast} />}
        {tab === "clients" && <ClientsView />}
        {tab === "ideas" && <IdeasView data={data} onReload={onReload} showToast={showToast} />}
        {tab === "resources" && <div className="view machines"><OfficeReadiness office={office} showToast={showToast} /><ResourcesView data={data} /></div>}
        {tab === "lab" && <LabView showToast={showToast} />}
        {tab === "control" && <AiControl showToast={showToast} />}
        {tab === "capabilities" && <Capabilities showToast={showToast} />}
        {tab === "sessions" && <WorkspaceView onNavigate={() => {}} />}
      </div>
    </div>
  );
}
