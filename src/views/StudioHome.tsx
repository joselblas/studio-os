import { useState } from "react";
import type { AgentRun, Bootstrap } from "../types";
import { StudioView } from "./StudioView";
import { ControlRoomView } from "./ControlRoomView";
import { CalendarView } from "./CalendarView";

interface Props {
  data: Bootstrap;
  activeRuns: AgentRun[];
  workingAgentIds: Set<string>;
  selectedDept: string | null;
  setSelectedDept: (d: string | null) => void;
  selectedAgent: string | null;
  setSelectedAgent: (a: string | null) => void;
  onReload: () => Promise<void> | void;
  showToast: (msg: string, error?: boolean) => void;
  enterRoom: (id: string) => void;
}

type Tab = "stage" | "control" | "calendar";

// Reception: the studio floor, plus the two cross-studio views (approvals and runs, schedule).
export function StudioHome(props: Props) {
  const [tab, setTab] = useState<Tab>("stage");
  const awaiting = props.activeRuns.filter((r) => r.status === "awaiting_approval").length;
  return (
    <div className="home">
      <div className="room-tabs home-tabs" role="tablist">
        {([["stage", "Studio floor"], ["control", `Control room${awaiting ? ` (${awaiting} need you)` : ""}`], ["calendar", "Calendar"]] as [Tab, string][]).map(([id, label]) => (
          <button key={id} role="tab" aria-selected={tab === id} className={`room-tab ${tab === id ? "active" : ""}`} onClick={() => setTab(id)}>
            {label}
          </button>
        ))}
      </div>
      <div className="home-body">
        {tab === "stage" && (
          <StudioView
            data={props.data}
            activeRuns={props.activeRuns}
            workingAgentIds={props.workingAgentIds}
            selectedDept={props.selectedDept}
            setSelectedDept={props.setSelectedDept}
            selectedAgent={props.selectedAgent}
            setSelectedAgent={props.setSelectedAgent}
            onReload={props.onReload as () => void}
            showToast={props.showToast}
            enterRoom={props.enterRoom}
          />
        )}
        {tab === "control" && <ControlRoomView data={props.data} activeRuns={props.activeRuns} onReload={props.onReload as () => Promise<void>} showToast={props.showToast} />}
        {tab === "calendar" && <CalendarView data={props.data} onReload={props.onReload as () => Promise<void>} showToast={props.showToast} />}
      </div>
    </div>
  );
}
