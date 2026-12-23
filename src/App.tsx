import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { check } from "@tauri-apps/plugin-updater";
import { api } from "./api";
import { useOffice } from "./office";
import type { AgentRun, Bootstrap, RunUpdate } from "./types";
import { StudioHome } from "./views/StudioHome";
import { RoomView } from "./views/RoomView";
import { PixelSprite } from "./components/PixelSprite";
import { DEPARTMENTS } from "./studio/departments";
import { SettingsView } from "./views/SettingsView";
import { Icon } from "./components/Icon";

type ViewId = "studio" | "game" | "video" | "app" | "design" | "clients" | "media" | "ai" | "settings";

// Home, the seven rooms (ids unchanged), and Settings pinned to the bottom.
const ROOM_NAV: { id: ViewId; label: string }[] = DEPARTMENTS.map((d) => ({ id: d.id as ViewId, label: d.name }));

function NavButton(p: { id: string; label: string; sprite: string; color?: string; active: boolean; onClick: () => void; badge?: number; working?: boolean; separated?: boolean }) {
  return (
    <button className={`nav-item ${p.active ? "active" : ""} ${p.separated ? "separated" : ""}`} onClick={p.onClick} title={p.label} aria-label={p.label} aria-current={p.active ? "page" : undefined}>
      <PixelSprite name={p.sprite} color={p.color ?? "var(--blue)"} size={20} className="nav-sprite" />
      <span className="nav-text">{p.label}</span>
      {p.working && <span className="nav-live" title="agents working" />}
      {!!p.badge && <span className="nav-badge" title="awaiting your approval">{p.badge}</span>}
    </button>
  );
}

export default function App() {
  const [view, setView] = useState<ViewId>("studio");
  const [data, setData] = useState<Bootstrap | null>(null);
  const [appVersion, setAppVersion] = useState("");
  const [chatBusy, setChatBusy] = useState<Record<string, string[]>>({});
  const [execBusy, setExecBusy] = useState<Record<string, { department: string; agent_id: string | null }>>({});
  // Executions waiting for a human decision: the specialist is shown asking for approval.
  const [execReview, setExecReview] = useState<Record<string, string | null>>({});
  // What the campaign agents are doing right now (real phase state), for the studio floor.
  const [campaignFloor, setCampaignFloor] = useState<{ agent_id: string; mode: string; label: string }[]>([]);
  useEffect(() => {
    let alive = true;
    const load = () => api.campaignFloor().then((r) => { if (alive) setCampaignFloor(r); }).catch(() => {});
    load();
    const un = [listen("campaign://update", load), listen("exec://update", load)];
    const iv = window.setInterval(() => { if (!document.hidden) load(); }, 4000);
    return () => { alive = false; window.clearInterval(iv); un.forEach((u) => u.then((f) => f())); };
  }, []);
  const office = useOffice(data?.agents ?? []);
  useEffect(() => {
    api.execList(null, null).then((l) => {
      const m: Record<string, string | null> = {};
      for (const e of l) if (e.state === "review_requested") m[e.id] = e.agent_id;
      setExecReview(m);
    }).catch(() => {});
  }, []);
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

  // Background onboarding (new client workspace, imported knowledge) finished: refetch.
  useEffect(() => {
    const un = listen("studio://data-changed", () => reload());
    return () => {
      un.then((f) => f());
    };
  }, [reload]);

  // Room chat answers in flight (message id -> room), so the stage and nav show real activity.
  useEffect(() => {
    const un = listen<{ message_id: string; status: string; department: string | null; owner: string | null }>("chat://update", (ev) => {
      const u = ev.payload;
      setChatBusy((prev) => {
        const next = { ...prev };
        if (u.status === "pending" && u.department) next[u.message_id] = [u.department, ...(u.owner && u.owner !== u.department ? [u.owner] : [])];
        else delete next[u.message_id];
        return next;
      });
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  // Specialist executions in flight: the agent doing the work is shown working, nothing else.
  useEffect(() => {
    const un = listen<{ id: string; department: string; agent_id: string | null; state: string }>("exec://update", (ev) => {
      const u = ev.payload;
      setExecBusy((prev) => {
        const next = { ...prev };
        if (u.state === "received" || u.state === "running") next[u.id] = { department: u.department, agent_id: u.agent_id };
        else delete next[u.id];
        return next;
      });
      setExecReview((prev) => {
        const next = { ...prev };
        if (u.state === "review_requested") next[u.id] = u.agent_id;
        else delete next[u.id];
        return next;
      });
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  // Listen for agent run updates from the Rust simulation/provider threads.
  useEffect(() => {
    const unlisten = listen<RunUpdate>("agent://run-update", (ev) => {
      const u = ev.payload;
      setLiveRuns((prev) => ({ ...prev, [u.run_id]: u }));
      if (["done", "awaiting_approval", "failed", "approved", "rejected"].includes(u.status)) {
        // Rust has already written the terminal state; this only drops the live entry and refetches.
        Promise.resolve()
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

  // Agents are "working" when a run is live or when their room's chat is producing an answer.
  const workingAgentIds = new Set(
    activeRuns.filter((r) => r.status === "running").map((r) => r.agent_id)
  );
  const busyRooms = new Set(Object.values(chatBusy).flat());
  // The agent that answers is the room lead (and the receptionist when she coordinates).
  for (const a of data.agents) {
    if (a.lead_of ? busyRooms.has(a.lead_of) : busyRooms.has(a.department)) workingAgentIds.add(a.id);
  }
  for (const e of Object.values(execBusy)) if (e.agent_id) workingAgentIds.add(e.agent_id);
  // Animation modes: real work and real pending reviews override the office's own discovery modes.
  const agentModes: Record<string, string> = { ...office.modes };
  if (office.snap === null && Object.keys(office.modes).length === 0) for (const a of data.agents) agentModes[a.id] = "idle";
  for (const id of Object.values(execReview)) if (id) agentModes[id] = "asking";
  for (const id of workingAgentIds) agentModes[id] = "working";
  const agentLabels: Record<string, string> = {};
  for (const f of campaignFloor) { agentModes[f.agent_id] = f.mode; agentLabels[f.agent_id] = f.label; if (["working", "inspecting", "thinking", "reviewing"].includes(f.mode)) workingAgentIds.add(f.agent_id); }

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
        <NavButton id="studio" label="Studio" sprite="studio" active={view === "studio"} onClick={() => setView("studio")} badge={data.runs.filter((r) => r.status === "awaiting_approval").length} />
        <div className="nav-label">Rooms</div>
        {ROOM_NAV.map((item) => (
          <NavButton key={item.id} id={item.id} label={item.label} sprite={item.id} color={DEPARTMENTS.find((d) => d.id === item.id)?.color} active={view === item.id} onClick={() => setView(item.id)} working={data.agents.some((a) => a.department === item.id && workingAgentIds.has(a.id))} />
        ))}
        <div className="nav-spacer" />
        <NavButton id="settings" label="Settings" sprite="settings" active={view === "settings"} onClick={() => setView("settings")} separated />
        <div className="sidebar-footer">
          Local-first, on this machine
          <br />{appVersion ? `v${appVersion}` : ""}
        </div>
      </aside>

      <main className="main">
        {view === "studio" && (
          <StudioHome
            data={data}
            activeRuns={activeRuns}
            workingAgentIds={workingAgentIds}
            agentModes={agentModes}
            agentLabels={agentLabels}
            office={office}
            selectedDept={selectedDept}
            setSelectedDept={setSelectedDept}
            selectedAgent={selectedAgent}
            setSelectedAgent={setSelectedAgent}
            onReload={reload}
            showToast={showToast}
            enterRoom={(id, pid) => {
              if (pid) localStorage.setItem(`studio-os.room.${id}.project`, pid);
              setView(id as ViewId);
            }}
          />
        )}
        {DEPARTMENTS.some((d) => d.id === view) && (
          <RoomView key={view} room={view} data={data} activeRuns={activeRuns} workingAgentIds={workingAgentIds} onReload={reload} showToast={showToast} />
        )}
        {view === "settings" && <SettingsView data={data} onReload={reload} showToast={showToast} />}
      </main>

      {toast && <div className={`toast ${toast.error ? "error" : ""}`}>{toast.msg}</div>}
    </div>
  );
}