import { useState } from "react";
import type { AgentRun, Bootstrap } from "../types";
import { StudioView } from "./StudioView";
import { ResourcesView } from "./ResourcesView";
import { ControlRoomView } from "./ControlRoomView";
import { CalendarView } from "./CalendarView";
import { RoomChat } from "../components/RoomChat";
import { PixelSprite } from "../components/PixelSprite";
import { OfficeReadiness } from "../components/OfficeReadiness";
import type { useOffice } from "../office";

interface Props {
  data: Bootstrap;
  activeRuns: AgentRun[];
  workingAgentIds: Set<string>;
  agentModes: Record<string, string>;
  agentLabels?: Record<string, string>;
  office: ReturnType<typeof useOffice>;
  selectedDept: string | null;
  setSelectedDept: (d: string | null) => void;
  selectedAgent: string | null;
  setSelectedAgent: (a: string | null) => void;
  onReload: () => Promise<void> | void;
  showToast: (msg: string, error?: boolean) => void;
  enterRoom: (id: string, projectId?: string | null) => void;
}

type Tab = "reception" | "stage" | "resources" | "control" | "calendar";

// Reception: the studio floor, plus the two cross-studio views (approvals and runs, schedule).
export function StudioHome(props: Props) {
  const [tab, setTab] = useState<Tab>("reception");
  const nora = props.data.agents.find((a) => a.lead_of === "studio");
  const real = props.data.projects.filter((p) => !p.is_sample);
  const awaiting = props.activeRuns.filter((r) => r.status === "awaiting_approval").length;
  return (
    <div className="home">
      <div className="room-tabs home-tabs" role="tablist">
        {([["reception", "Reception"], ["stage", "Studio floor"], ["resources", "Resources"], ["control", `Control room${awaiting ? ` (${awaiting} need you)` : ""}`], ["calendar", "Calendar"]] as [Tab, string][]).map(([id, label]) => (
          <button key={id} role="tab" aria-selected={tab === id} className={`room-tab ${tab === id ? "active" : ""}`} onClick={() => setTab(id)}>
            {label}
          </button>
        ))}
      </div>
      <OfficeReadiness office={props.office} showToast={props.showToast} />
      <div className="home-body">
        {tab === "reception" && (
          <div className="reception">
            <div className="reception-head">
              <PixelSprite name="studio" size={36} />
              <div>
                <div className="reception-name">{nora?.name ?? "Reception"}</div>
                <div className="muted">{nora?.role ?? "Receptionist and studio coordinator"}</div>
              </div>
            </div>
            <RoomChat
              department="studio"
              projectId={null}
              projectName={null}
              greeting={`Hi, I'm ${nora?.name ?? "the receptionist"}. ${props.office?.snap ? `${props.office.snap.phase === "discovering" ? "I am still checking the studio's resources." : props.office.snap.phase === "action_required" ? "Something needs you before the studio can work: " : ""}${props.office.snap.phase === "discovering" ? "" : props.office.snap.message} ` : ""}Tell me what you need. I know the studio's projects and clients and I bring in the right room lead. To start recorded work, ask in the project's room.`}
              suggestions={real.filter((p) => p.department !== "ai").slice(0, 3).map((p) => `What is the current state of ${p.name}?`)}
              showToast={props.showToast}
              onReload={props.onReload as () => Promise<void>}
              onOpenRoom={(room, pid) => props.enterRoom(room, pid)}
            />
          </div>
        )}
        {tab === "stage" && (
          <StudioView
            data={props.data}
            activeRuns={props.activeRuns}
            workingAgentIds={props.workingAgentIds}
            agentModes={props.agentModes}
            agentLabels={props.agentLabels}
            selectedDept={props.selectedDept}
            setSelectedDept={props.setSelectedDept}
            selectedAgent={props.selectedAgent}
            setSelectedAgent={props.setSelectedAgent}
            onReload={props.onReload as () => void}
            showToast={props.showToast}
            enterRoom={props.enterRoom}
          />
        )}
        {tab === "resources" && <ResourcesView data={props.data} />}
        {tab === "control" && <ControlRoomView data={props.data} activeRuns={props.activeRuns} onReload={props.onReload as () => Promise<void>} showToast={props.showToast} />}
        {tab === "calendar" && <CalendarView data={props.data} onReload={props.onReload as () => Promise<void>} showToast={props.showToast} />}
      </div>
    </div>
  );
}
