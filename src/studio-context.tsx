import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import type { CoreJob, JobState } from "./vendor/ai-core-ui";
import { api } from "./api";
import type { Agent, Bootstrap } from "./types";
import type { useOffice } from "./office";

export type Step = { stage: string; status: string; detail: string; at: string };
/** A recorded execution, as the backend stores it. */
export interface Exec {
  id: string; project_id: string | null; department: string; agent_id: string | null; agent_name: string | null;
  playbook: string; title: string; request: string; state: string; steps: Step[];
  plan: { model?: string; model_reason?: string; warnings?: string[]; revises?: string | null; follows?: string | null };
  deliverable: string;
  evidence: { label: string; kind: string; text?: string; path?: string }[];
  validation: { ok?: boolean; truncated?: string | null; missing_sections?: string[]; unsupported_numbers?: string[]; unsupported_count?: number; boundary_flags?: string[]; checks?: { name: string; ok: boolean; detail: string }[] };
  review_note: string | null; model_ref: string | null; tokens_in: number | null; tokens_out: number | null; usage_source: string;
  wall_ms: number | null; error: string | null; created_at: string; started_at: string | null; finished_at: string | null;
}

export function jobState(e: Pick<Exec, "state" | "error" | "steps">): JobState {
  switch (e.state) {
    case "received": return "queued";
    case "running": return "running";
    case "review_requested": return "review";
    case "approved": return "done";
    case "rejected": return "discarded";
    default: return e.error?.startsWith("Stopped by you") ? "stopped" : "failed";
  }
}

export function toJob(e: Exec, agents: Agent[]): CoreJob {
  const a = agents.find((x) => x.id === e.agent_id);
  return { id: e.id, title: e.title, state: jobState(e), stage: e.steps[e.steps.length - 1]?.stage, detail: e.steps[e.steps.length - 1]?.detail, startedAt: e.created_at, agent: { id: a?.id ?? e.agent_id ?? "studio", name: a?.name ?? e.agent_name ?? "Studio", color: a?.color ?? "#2350e8" } };
}

/** The version of a piece that counts now: changes and retries replace the one they came from. */
export function newest(execs: Exec[], id: string, others: string[] = []): Exec | undefined {
  let cur = execs.find((e) => e.id === id);
  for (let i = 0; cur && i < 30; i++) {
    const next = execs.find((e) => e.plan?.revises === cur!.id || e.plan?.follows === cur!.id);
    // A later message already shows that version: this card stays with its own.
    if (!next || others.includes(next.id)) return cur;
    cur = next;
  }
  return cur;
}
/** Nothing newer came from it. */
export const isLatest = (execs: Exec[], e: Exec) => !execs.some((x) => x.plan?.revises === e.id || x.plan?.follows === e.id);

/** Every recorded job, kept fresh by the backend's own events. */
export function useExecs() {
  const [execs, setExecs] = useState<Exec[]>([]);
  const timer = useRef<number>(0);
  const load = useCallback(() => {
    api.execList(null, null).then((l) => setExecs(l as Exec[])).catch(() => {});
  }, []);
  useEffect(() => {
    load();
    const un = listen<{ id: string; state: string }>("exec://update", (ev) => {
      setExecs((p) => p.map((e) => (e.id === ev.payload.id ? { ...e, state: ev.payload.state } : e)));
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(load, 120);
    });
    return () => { un.then((f) => f()); window.clearTimeout(timer.current); };
  }, [load]);
  return { execs, reloadExecs: load };
}

export interface StudioCtx {
  data: Bootstrap;
  execs: Exec[];
  jobs: CoreJob[];
  modes: Record<string, string>;
  office: ReturnType<typeof useOffice>;
  reload: () => Promise<void>;
  reloadExecs: () => void;
  toast: (msg: string, error?: boolean) => void;
  /** Puts words in the ask bar, ready to finish. The person sends them. */
  ask: (text: string) => void;
  go: (view: string, projectId?: string | null) => void;
  openJob: (id: string | null) => void;
}

const Ctx = createContext<StudioCtx | null>(null);
export const StudioProvider = Ctx.Provider;
export function useStudio(): StudioCtx {
  const c = useContext(Ctx);
  if (!c) throw new Error("useStudio outside the provider");
  return c;
}

/** The word used when the ask bar is filled from elsewhere. */
export const ASK_EVENT = "studio:ask";
export const DOCK_EVENT = "studio:dock";
export function useAskRequests(fill: (text: string) => void, active: boolean) {
  const cb = useRef(fill);
  cb.current = fill;
  useEffect(() => {
    if (!active) return;
    const f = (e: Event) => { e.preventDefault(); cb.current((e as CustomEvent<string>).detail); };
    window.addEventListener(ASK_EVENT, f);
    return () => window.removeEventListener(ASK_EVENT, f);
  }, [active]);
}

export function useNextEvent(data: Bootstrap | null) {
  return useMemo(() => {
    if (!data) return null;
    const today = localDate();
    return data.calendar.filter((e) => e.date >= today).sort((a, b) => a.date.localeCompare(b.date) || a.notes.localeCompare(b.notes))[0] ?? null;
  }, [data]);
}

export function localDate(plus = 0): string {
  const d = new Date();
  d.setDate(d.getDate() + plus);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function dayWord(date: string): string {
  if (date === localDate()) return "Today";
  if (date === localDate(1)) return "Tomorrow";
  if (date === localDate(-1)) return "Yesterday";
  return new Date(`${date}T12:00:00`).toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short" });
}
export const timeOf = (notes: string) => (/^\d{2}:\d{2}$/.test(notes) ? notes : "");
