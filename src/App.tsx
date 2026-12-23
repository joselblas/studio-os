import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { useOffice } from "./office";
import type { AgentRun, Bootstrap, RunUpdate } from "./types";
import { isBusy, SideNav, useTheme, type NavItem } from "./vendor/ai-core-ui";
import { AskDock } from "./components/AskDock";
import { JobSheet } from "./components/JobCard";
import { ASK_EVENT, DOCK_EVENT, dayWord, isLatest, StudioProvider, timeOf, toJob, useExecs, useNextEvent, type StudioCtx } from "./studio-context";
import { useUpdate } from "./update";
import { AgendaView } from "./views/AgendaView";
import { HomeView } from "./views/HomeView";
import { MAKING_ROOMS, RoomsView } from "./views/RoomsView";
import { RoomView } from "./views/RoomView";
import { DEPARTMENTS } from "./studio/departments";
import { SettingsView } from "./views/SettingsView";
import { Icon } from "./components/Icon";

type ViewId = "studio" | "agenda" | "rooms" | "game" | "video" | "app" | "design" | "clients" | "media" | "ai" | "settings";
const VIEWS = ["studio", "agenda", "rooms", "settings", ...DEPARTMENTS.map((d) => d.id)];

/** What a busy person's bubble says on the floor: the step, in two words. */
const STEP_LABEL: Record<string, string> = { queue: "Waiting", request: "On it", context: "Reading", memory: "Remembering", tools: "Checking", execution: "Working", check: "Second pass", deliverable: "Finishing", validation: "Reviewing" };
const STEP_MODE: Record<string, string> = { queue: "waiting", context: "inspecting", memory: "inspecting", tools: "inspecting", check: "reviewing", validation: "reviewing" };

export default function App() {
  const [view, setView] = useState<ViewId>("studio");
  const [data, setData] = useState<Bootstrap | null>(null);
  const [appVersion, setAppVersion] = useState("");
  const [chatBusy, setChatBusy] = useState<Record<string, string[]>>({});
  const { execs, reloadExecs } = useExecs();
  const [openJobId, setOpenJobId] = useState<string | null>(null);
  const [settingsTab, setSettingsTab] = useState<string | undefined>(undefined);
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
    api.appInfo().then((i) => setAppVersion(i.version)).catch(() => {});
  }, []);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [toast, setToast] = useState<{ msg: string; error?: boolean } | null>(null);
  const theme = useTheme("studio-os.theme", "light");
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
    toastTimer.current = window.setTimeout(() => setToast(null), error ? 5200 : 2600);
  }, []);

  const updates = useUpdate(!!data && data.settings.auto_update_check !== "0");
  const nextEvent = useNextEvent(data);

  const ask = useCallback((text: string) => {
    // The ask bar on screen takes it. If there is none, the dock opens.
    const free = window.dispatchEvent(new CustomEvent(ASK_EVENT, { detail: text, cancelable: true }));
    if (free) window.dispatchEvent(new CustomEvent(DOCK_EVENT, { detail: text }));
  }, []);
  // From anywhere: Cmd+K and type.
  useEffect(() => {
    const f = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        ask("");
      }
    };
    window.addEventListener("keydown", f);
    return () => window.removeEventListener("keydown", f);
  }, [ask]);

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
              showToast("Finished. It is waiting for your approval.");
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
  const agentLabels: Record<string, string> = {};
  const running = execs.filter((e) => e.state === "running" || e.state === "received");
  for (const e of running) if (e.agent_id) workingAgentIds.add(e.agent_id);
  // Animation modes: real work and real pending reviews override the office's own discovery modes.
  const agentModes: Record<string, string> = { ...office.modes };
  if (office.snap === null && Object.keys(office.modes).length === 0) for (const a of data.agents) agentModes[a.id] = "idle";
  for (const e of execs) if (e.state === "review_requested" && e.agent_id && !e.playbook.startsWith("video.") && isLatest(execs, e)) { agentModes[e.agent_id] = "asking"; agentLabels[e.agent_id] = "Ready for you"; }
  for (const id of workingAgentIds) { agentModes[id] = "working"; agentLabels[id] = "Answering"; }
  for (const e of running) if (e.agent_id) { const st = e.steps[e.steps.length - 1]?.stage ?? "request"; agentModes[e.agent_id] = STEP_MODE[st] ?? "working"; agentLabels[e.agent_id] = STEP_LABEL[st] ?? "Working"; }
  for (const f of campaignFloor) { agentModes[f.agent_id] = f.mode; agentLabels[f.agent_id] = f.label; if (["working", "inspecting", "thinking", "reviewing"].includes(f.mode)) workingAgentIds.add(f.agent_id); }

  const go = (v: string, projectId?: string | null) => {
    if (projectId) localStorage.setItem(`studio-os.room.${v}.project`, projectId);
    if (v !== "settings") setSettingsTab(undefined);
    if (VIEWS.includes(v)) setView(v as ViewId);
  };
  const jobs = execs.map((e) => toJob(e, data.agents));
  const ready = execs.filter((e) => e.state === "review_requested" && !e.playbook.startsWith("video.") && isLatest(execs, e));
  const busyIn = (room: string) => data.agents.some((a) => a.department === room && isBusy(agentModes[a.id] ?? ""));
  const roomColor = (id: string) => DEPARTMENTS.find((d) => d.id === id)?.color ?? "#2350e8";
  const items: NavItem[] = [
    { id: "studio", label: "My studio", icon: <Icon name="studio" />, tone: "#2350e8", badge: ready.length, badgeLabel: `${ready.length} ready for you` },
    { id: "agenda", label: "Agenda", icon: <Icon name="calendar" />, tone: "#d14a4a" },
    { id: "rooms", label: "Rooms", icon: <Icon name="workspace" />, tone: "#7a58d6", live: !MAKING_ROOMS.includes(view) && view !== "rooms" && MAKING_ROOMS.some(busyIn), children: MAKING_ROOMS.map((id) => ({ id, label: DEPARTMENTS.find((d) => d.id === id)!.name, icon: <Icon name={{ game: "play", video: "camera", app: "code", design: "edit", media: "send" }[id]!} size={13} />, tone: roomColor(id), live: busyIn(id) })) },
    { id: "clients", label: "Clients", icon: <Icon name="user" />, tone: "#3f8f57", live: busyIn("clients") },
    { id: "ai", label: "AI Lab", icon: <Icon name="lab" />, tone: "#2f7fc4", live: busyIn("ai") },
  ];
  const ctx: StudioCtx = { data, execs, jobs, modes: agentModes, office, reload, reloadExecs, toast: showToast, ask, go, openJob: setOpenJobId };
  const leaf = nextEvent ? new Date(`${nextEvent.date}T12:00:00`) : null;

  return (
    <StudioProvider value={ctx}>
      <div className="app">
        <SideNav
          mark={<span className="brand-mark" aria-hidden="true">SO</span>}
          name={<><b>Studio</b> OS</>}
          items={items}
          active={view}
          onSelect={go}
          next={nextEvent && leaf ? { month: leaf.toLocaleDateString("en-GB", { month: "short" }).toLowerCase(), day: String(leaf.getDate()), title: nextEvent.title, when: `${dayWord(nextEvent.date)} ${timeOf(nextEvent.notes)}`.trim(), onOpen: () => go("agenda") } : null}
          settings={{ id: "settings", label: "Settings", icon: <Icon name="settings" /> }}
          theme={{ dark: theme.theme === "dark", onToggle: theme.toggle, label: theme.theme === "dark" ? "Use the light theme" : "Use the dark theme" }}
          update={updates.available ? { label: `New version ${updates.available.version}`, onOpen: () => { setSettingsTab("about"); setView("settings"); } } : null}
          footer={<>{appVersion && <>Version {appVersion}<br /></>}{data.settings.studio_name || "My Studio"}</>}
        />
        <main className="main">
          {view === "studio" && <HomeView activeRuns={activeRuns} workingAgentIds={workingAgentIds} agentLabels={agentLabels} />}
          {view === "agenda" && <AgendaView />}
          {view === "rooms" && <RoomsView />}
          {DEPARTMENTS.some((d) => d.id === view) && <RoomView key={view} room={view} data={data} activeRuns={activeRuns} workingAgentIds={workingAgentIds} onReload={reload} showToast={showToast} />}
          {view === "settings" && <SettingsView key={settingsTab ?? "general"} initialTab={settingsTab} updates={updates} data={data} onReload={reload} showToast={showToast} />}
        </main>
        <AskDock hidden={view === "studio"} />
        {openJobId && <JobSheet id={openJobId} onClose={() => setOpenJobId(null)} />}
        {toast && <div className={`toast ${toast.error ? "error" : ""}`} role={toast.error ? "alert" : "status"}>{toast.msg}</div>}
      </div>
    </StudioProvider>
  );
}
