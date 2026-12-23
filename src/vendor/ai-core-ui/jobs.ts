export type JobState = "queued" | "running" | "review" | "done" | "discarded" | "failed" | "stopped";

/** A piece of background work, whatever engine runs it. */
export interface CoreJob {
  id: string;
  title: string;
  state: JobState;
  agent: { id: string; name: string; color: string };
  /** The step being done now, in the engine's own word: context, memory, execution... */
  stage?: string;
  detail?: string;
  startedAt?: string;
}

const STAGE: Record<string, string> = {
  queue: "Waiting for a free place", request: "Reading the request", context: "Gathering what we know", memory: "Searching the studio's memory",
  specialist: "Getting ready", provider: "Getting ready", tools: "Opening the tools", execution: "Working on it", check: "Doing a second pass",
  deliverable: "Finishing", validation: "Checking the result", review: "Ready for you",
};

/** One short line a person understands. */
export function stageText(job: Pick<CoreJob, "state" | "stage">): string {
  if (job.state === "review") return "Ready for you";
  if (job.state === "failed") return "Could not finish";
  if (job.state === "stopped") return "Stopped";
  if (job.state === "done") return "Kept";
  if (job.state === "discarded") return "Discarded";
  return STAGE[job.stage ?? ""] ?? (job.state === "queued" ? "Waiting to start" : "Working on it");
}

export function elapsed(startedAt: string | undefined, now: number): string {
  if (!startedAt) return "";
  const s = Math.max(0, Math.round((now - new Date(startedAt.replace(" ", "T")).getTime()) / 1000));
  if (Number.isNaN(s)) return "";
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
}

const ORDER: JobState[] = ["running", "queued", "review", "failed", "stopped", "done", "discarded"];
/** Moving first, then what waits for the person, then history. Newest first inside a group. */
export function sortJobs<T extends CoreJob>(jobs: T[]): T[] {
  return [...jobs].sort((a, b) => ORDER.indexOf(a.state) - ORDER.indexOf(b.state) || (b.startedAt ?? "").localeCompare(a.startedAt ?? ""));
}
