import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { check } from "@tauri-apps/plugin-updater";
import { api } from "./api";
import type { AgentRun, Bootstrap, RunUpdate } from "./types";
import { StudioView } from "./views/StudioView";
import { ProjectsView } from "./views/ProjectsView";
import { TasksView } from "./views/TasksView";
import { AgentsView } from "./views/AgentsView";
import { ControlRoomView } from "./views/ControlRoomView";
import { ClientsView } from "./views/ClientsView";
import { CalendarView } from "./views/CalendarView";
import { IdeasView } from "./views/IdeasView";
import { LabView } from "./views/LabView";
import { SettingsView } from "./views/SettingsView";
import { WorkspaceView } from "./views/WorkspaceView";
import { Icon } from "./components/Icon";

type ViewId =
  | "studio"
  | "projects"
  | "tasks"
  | "agents"
  | "control"
  | "workspace"
  | "lab"
  | "clients"
  | "calendar"
  | "ideas"
  | "settings";

const NAV: { id: ViewId; label: string; icon: string }[] = [
  { id: "studio", label: "Studio", icon: "studio" },
  { id: "projects", label: "Projects", icon: "projects" },
  { id: "tasks", label: "Tasks", icon: "tasks" },
  { id: "agents", label: "Agents", icon: "agents" },
  { id: "control", label: "Control Room", icon: "control" },
  { id: "workspace", label: "Workspace", icon: "workspace" },
  { id: "lab", label: "AI Lab", icon: "lab" },
  { id: "clients", label: "Clients", icon: "clients" },
  { id: "calendar", label: "Calendar", icon: "calendar" },
  { id: "ideas", label: "Ideas", icon: "ideas" },
  { id: "settings", label: "Settings", icon: "settings" },
];

export default function App() {
  const [view, setView] = useState<ViewId>("studio");
  const [data, setData] = useState<Bootstrap | null>(null);
  const [appVersion, setAppVersion] = useState("");
  useEffect(() => {
    api.appInfo().then((i) => setAppVersion(i.version)).catch(() => {});
  }, []);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [toast, setToast] = useState<{ msg: string; error?: boolean } | null>(null);
  const [selectedDept, setSelectedDept] = useState<string | null>(null);
  const [selectedAgent, setSelectedAgent] = useState<string | null>(null);
  const [liveRuns, setLiveRuns] = useState<Record<string, RunUpdate>>({});
  const toastTimer = useRef<number | null>(null);

  const reload = useCallback(async () => {
    try {
      const b = await api.bootstrap();
      setData(b);
      setLoadError(null);
    } catch (e) {
      setLoadError(String(e));
    }
  }, []);

  useEffect(() => {
    reload();
  }, [reload]);

  const showToast = useCallback((msg: string, error?: boolean) => {
    setToast({ msg, error });
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 2600);
  }, []);

  // Silent update check on launch (can be turned off in Settings > General). Failures are not shown.
  const updateChecked = useRef(false);
  const autoCheck = data ? data.settings.auto_update_check !== "0" : false;
  useEffect(() => {
    if (!data || !autoCheck || updateChecked.current) return;
    updateChecked.current = true;
    check()
      .then((u) => u && showToast(`Update ${u.version} available. See Settings > About.`))
      .catch(() => {});
  }, [data, autoCheck, showToast]);

  // Listen for agent run updates from the Rust simulation/provider threads.
  useEffect(() => {
    const unlisten = listen<RunUpdate>("agent://run-update", (ev) => {
      const u = ev.payload;
      setLiveRuns((prev) => ({ ...prev, [u.run_id]: u }));
      if (["done", "awaiting_approval", "failed", "approved", "rejected"].includes(u.status)) {
        // Persist terminal state, then drop from live map.
        api
          .finishRun(u.run_id, u.status, u.output, u.tokens_in, u.tokens_out, u.cost_estimate, u.mode === "live")
          .then(() => {
            setLiveRuns((prev) => {
              const next = { ...prev };
              delete next[u.run_id];
              return next;
            });
            reload();
            if (u.status === "awaiting_approval") {
              showToast("Agent finished — waiting for your approval in the Control Room");
            } else if (u.status === "done") {
              showToast("Agent run completed");
            } else if (u.status === "failed") {
              showToast(`Agent run failed: ${u.progress}`, true);
            }
          })
          .catch((e) => showToast(String(e), true));
      }
    });
    return () => {
      unlisten.then((f) => f());
    };
  }, [reload, showToast]);

  const activeRuns = useMemo(() => {
    if (!data) return [] as AgentRun[];
    const live: AgentRun[] = Object.values(liveRuns).map((u) => ({
      id: u.run_id,
      agent_id: u.agent_id,
      task_id: u.task_id,
      project_id: u.task_id
        ? data.tasks.find((t) => t.id === u.task_id)?.project_id ?? null
        : null,
      status: u.status,
      mode: u.mode,
      started_at: "",
      finished_at: null,
      tokens_in: u.tokens_in,
      tokens_out: u.tokens_out,
      cost_estimate: u.cost_estimate,
      cost_measured: u.mode === "live",
      output: u.output ?? "",
      progress: u.progress,
    }));
    return [...live, ...data.runs];
  }, [data, liveRuns]);

  if (loadError) {
    return (
      <div style={{ display: "grid", placeItems: "center", height: "100vh", padding: 40 }}>
        <div className="card" style={{ maxWidth: 480, textAlign: "center" }}>
          <div style={{ color: "var(--st-bad)", marginBottom: 10, display: "grid", placeItems: "center" }}><Icon name="alert" size={28} /></div>
          <h2 style={{ marginBottom: 8 }}>Studio OS could not start</h2>
          <p style={{ color: "var(--text-dim)", fontSize: 13 }}>{loadError}</p>
        </div>
      </div>
    );
  }

  if (!data) {
    return (
      <div style={{ display: "grid", placeItems: "center", height: "100vh" }}>
        <div style={{ color: "var(--text-dim)", fontSize: 14 }}>Opening the studio…</div>
      </div>
    );
  }

  const workingAgentIds = new Set(
    activeRuns.filter((r) => r.status === "running").map((r) => r.agent_id)
  );

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark">SO</div>
          <div>
            <div className="brand-name">Studio OS</div>
            <div className="brand-sub">{data.settings.studio_name || "My Studio"}</div>
          </div>
        </div>
        {NAV.map((item) => (
          <button
            key={item.id}
            className={`nav-item ${view === item.id ? "active" : ""}`}
            onClick={() => setView(item.id)}
            title={item.label}
            aria-label={item.label}
            aria-current={view === item.id ? "page" : undefined}
          >
            <Icon name={item.icon} className="nav-icon" />
            {item.label}
          </button>
        ))}
        <div className="sidebar-footer">
          Local-first, on this machine
          <br />{appVersion ? `v${appVersion}` : ""}
        </div>
      </aside>

      <main className="main">
        {view === "studio" && (
          <StudioView
            data={data}
            activeRuns={activeRuns}
            workingAgentIds={workingAgentIds}
            selectedDept={selectedDept}
            setSelectedDept={setSelectedDept}
            selectedAgent={selectedAgent}
            setSelectedAgent={setSelectedAgent}
            onReload={reload}
            showToast={showToast}
            openLab={() => setView("lab")}
          />
        )}
        {view === "projects" && (
          <ProjectsView data={data} onReload={reload} showToast={showToast} />
        )}
        {view === "tasks" && (
          <TasksView
            data={data}
            activeRuns={activeRuns}
            onReload={reload}
            showToast={showToast}
          />
        )}
        {view === "agents" && (
          <AgentsView
            data={data}
            activeRuns={activeRuns}
            workingAgentIds={workingAgentIds}
            onReload={reload}
            showToast={showToast}
          />
        )}
        {view === "control" && (
          <ControlRoomView data={data} activeRuns={activeRuns} onReload={reload} showToast={showToast} />
        )}
        {view === "workspace" && <WorkspaceView onNavigate={(v) => setView(v as ViewId)} />}
        {view === "lab" && <LabView showToast={showToast} />}
        {view === "clients" && <ClientsView data={data} onReload={reload} showToast={showToast} />}
        {view === "calendar" && <CalendarView data={data} onReload={reload} showToast={showToast} />}
        {view === "ideas" && <IdeasView data={data} onReload={reload} showToast={showToast} />}
        {view === "settings" && (
          <SettingsView data={data} onReload={reload} showToast={showToast} />
        )}
      </main>

      {toast && <div className={`toast ${toast.error ? "error" : ""}`}>{toast.msg}</div>}
    </div>
  );
}