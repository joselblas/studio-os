import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";

export interface OfficeStep { id: string; agent: string; label: string; state: "running" | "ok" | "limited" | "failed" | "skipped"; detail: string }
export interface OfficeSnap {
  phase: "discovering" | "ready" | "action_required";
  message: string;
  started_at?: string;
  updated_at?: string;
  steps: OfficeStep[];
  limitations: { id: string; text: string }[];
  actions: { id: string; executor?: string; label: string; detail: string }[];
}

interface Agent { id: string; name: string }

/** Office state from the backend plus the animation mode of every character. Modes follow real events only. */
export function useOffice(agents: Agent[]) {
  const [snap, setSnap] = useState<OfficeSnap | null>(null);
  const [mode, setModeState] = useState("turbo");
  const [allowed, setAllowed] = useState<string[]>([]);
  const [modes, setModes] = useState<Record<string, string>>({});
  const awake = useRef<Set<string>>(new Set());
  const timers = useRef<Record<string, number>>({});
  // Steps that start while someone is still waking up wait here. The verdict cancels them, or a
  // quick check would leave a character busy for ever.
  const late = useRef<number[]>([]);
  const agentsRef = useRef(agents);
  agentsRef.current = agents;

  const idOf = (name: string) => agentsRef.current.find((a) => a.name.toLowerCase() === name.toLowerCase())?.id;
  const setFor = (name: string, m: string, thenIdle?: number) => {
    const id = idOf(name);
    if (!id) return;
    window.clearTimeout(timers.current[id]);
    setModes((p) => ({ ...p, [id]: m }));
    // Checking something never lasts for ever: whoever forgot to say it ended goes back to idle.
    thenIdle ??= m === "inspecting" ? 20000 : undefined;
    if (thenIdle) timers.current[id] = window.setTimeout(() => setModes((p) => ({ ...p, [id]: "idle" })), thenIdle);
  };

  const refresh = () => api.officeState().then((r: any) => { setSnap(r.snapshot?.phase ? r.snapshot : null); setModeState(r.mode); setAllowed(r.allowed ?? []); }).catch(() => {});

  useEffect(() => {
    refresh();
    const subs = [
      listen<OfficeSnap>("office://state", (ev) => {
        setSnap(ev.payload);
        api.officeState().then((r: any) => { setModeState(r.mode); setAllowed(r.allowed ?? []); }).catch(() => {});
        if (ev.payload.phase !== "discovering") {
          late.current.forEach((t) => window.clearTimeout(t));
          late.current = [];
          setModes((p) => Object.fromEntries(Object.entries(p).map(([k, m]) => [k, m === "inspecting" ? "idle" : m])));
          // Everyone who never got a task wakes up now; Nora announces the verdict.
          for (const a of agentsRef.current) {
            if (!awake.current.has(a.id)) { awake.current.add(a.id); setFor(a.name, "waking", 1400); }
          }
          window.setTimeout(() => setFor("nora", ev.payload.phase === "ready" ? "ready" : "asking", ev.payload.phase === "ready" ? 5000 : undefined), 1500);
        }
      }),
      listen<{ agent: string; state: string; ok: boolean | null }>("office://activity", (ev) => {
        const { agent, state } = ev.payload;
        const id = idOf(agent);
        if (!id) return;
        const target = state === "waking" ? "waking" : state;
        if (!awake.current.has(id) && state !== "waking") {
          awake.current.add(id);
          setFor(agent, "waking", 1200);
          late.current.push(window.setTimeout(() => setFor(agent, target, target === "thinking" || target === "failed" ? 2800 : undefined), 1250));
        } else {
          if (state === "waking") awake.current.add(id);
          setFor(agent, target, target === "thinking" ? 2800 : target === "failed" ? 6000 : target === "waking" ? 1400 : undefined);
        }
      }),
    ];
    return () => { subs.forEach((s) => s.then((f) => f())); Object.values(timers.current).forEach((t) => window.clearTimeout(t)); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Before the first event the office is asleep, but only if a discovery is actually under way.
  const asleep = (snap?.phase ?? "discovering") === "discovering" && snap === null;
  return { snap, mode, allowed, modes, asleep, refresh };
}
