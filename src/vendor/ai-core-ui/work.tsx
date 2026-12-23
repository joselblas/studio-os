import { useEffect, useState } from "react";
import { Character } from "./character";
import { elapsed, stageText, type CoreJob } from "./jobs";

export function modeOf(job: Pick<CoreJob, "state" | "stage">): string {
  switch (job.state) {
    case "queued": return "waiting";
    case "review": return "asking";
    case "failed": return "failed";
    case "done": return "ready";
    case "running": return job.stage === "context" || job.stage === "memory" || job.stage === "tools" ? "inspecting" : job.stage === "validation" || job.stage === "check" ? "reviewing" : job.stage === "queue" ? "waiting" : "working";
    default: return "idle";
  }
}

/** One job: who, what, which step, how long. */
export function JobRow({ job, onOpen, onStop, stopLabel = "Stop" }: { job: CoreJob; onOpen?: () => void; onStop?: () => void; stopLabel?: string }) {
  const live = job.state === "running" || job.state === "queued";
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!live) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [live]);
  return (
    <div className="aic-job" data-state={job.state}>
      <button className="aic-job-main" onClick={onOpen} disabled={!onOpen}>
        <Character id={job.agent.id} color={job.agent.color} mode={modeOf(job)} size={2} />
        <span className="aic-job-text">
          <span className="aic-job-title">{job.title}</span>
          <span className="aic-job-step"><b>{job.agent.name}</b> {stageText(job)}{live && job.startedAt ? ` · ${elapsed(job.startedAt, now)}` : ""}</span>
        </span>
      </button>
      {live && onStop && <button className="aic-job-stop" onClick={onStop} aria-label={`${stopLabel}: ${job.title}`} title={stopLabel}><span /></button>}
    </div>
  );
}
