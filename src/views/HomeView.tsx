import { useState } from "react";
import { RoomChat } from "../components/RoomChat";
import { FloorPanel } from "../components/FloorPanel";
import { localDate, useStudio } from "../studio-context";
import type { AgentRun } from "../types";
import { StudioView } from "./StudioView";

interface Props { activeRuns: AgentRun[]; workingAgentIds: Set<string>; agentLabels: Record<string, string> }

function hello(): string {
  const h = new Date().getHours();
  return h < 6 ? "Still up?" : h < 13 ? "Good morning" : h < 20 ? "Good afternoon" : "Good evening";
}

/** Home: ask on the left, see it happen on the right. */
export function HomeView({ activeRuns, workingAgentIds, agentLabels }: Props) {
  const { data, modes, go, toast } = useStudio();
  const [stage, setStage] = useState(false);
  const [dept, setDept] = useState<string | null>(null);
  const [agent, setAgent] = useState<string | null>(null);

  if (stage)
    return (
      <div className="stage-full">
        <button className="btn small stage-back" onClick={() => setStage(false)}>Back to the chat</button>
        <StudioView data={data} activeRuns={activeRuns} workingAgentIds={workingAgentIds} agentModes={modes} agentLabels={agentLabels} selectedDept={dept} setSelectedDept={setDept} selectedAgent={agent} setSelectedAgent={setAgent} onReload={() => {}} showToast={toast} enterRoom={(id) => go(id)} />
      </div>
    );

  const real = data.projects.filter((p) => p.id !== "studio-inbox" && p.department !== "ai" && p.status !== "done").sort((a, b) => b.updated_at.localeCompare(a.updated_at));
  const client = data.clients[0];
  const soon = data.calendar.find((e) => e.date === localDate() || e.date === localDate(1));
  const suggestions = [
    "What do I have pending?",
    real[0] ? `Prepare the next three steps for ${real[0].name}` : "Create a project called ",
    client ? `Write a short follow-up message for ${client.name}` : "Write a post about what I am building",
    soon ? `Prepare me for "${soon.title}"` : "Remind me tomorrow at 10 to ",
  ];
  return (
    <div className="home2">
      <RoomChat department="studio" projectId={null} autoFocus placeholder="Ask for anything. The studio does it while you carry on." suggestions={suggestions}
        welcome={<><h1>{hello()}</h1><p>Say what you need, in Spanish or English. I create it, or hand it to the right person and you watch them work.</p></>} />
      <FloorPanel activeRuns={activeRuns} workingAgentIds={workingAgentIds} agentLabels={agentLabels} onExpand={() => setStage(true)} />
    </div>
  );
}
