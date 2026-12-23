import { Character, isBusy, sortJobs, stageText } from "../vendor/ai-core-ui";
import { PixelSprite } from "../components/PixelSprite";
import { DEPT_MAP } from "../studio/departments";
import { useStudio } from "../studio-context";
import { ProjectsView } from "./ProjectsView";

export const MAKING_ROOMS = ["game", "video", "app", "design", "media"];

/** The rooms where things get made, with who is in each one and what they are on. */
export function RoomsView() {
  const { data, jobs, modes, go } = useStudio();
  return (
    <div className="rooms">
      <div className="rooms-grid">
        {MAKING_ROOMS.map((id) => {
          const d = DEPT_MAP[id];
          const people = data.agents.filter((a) => a.department === id).sort((a, b) => Number(!!b.lead_of) - Number(!!a.lead_of)).slice(0, 3);
          const job = sortJobs(jobs.filter((j) => people.some((p) => p.id === j.agent.id) && ["running", "queued", "review"].includes(j.state)))[0];
          const n = data.projects.filter((p) => p.department === id && p.status !== "done").length;
          return (
            <button key={id} className="room-card" style={{ ["--room" as string]: d.color }} onClick={() => go(id)}>
              <span className="room-card-top"><PixelSprite name={id} color={d.color} size={26} /><strong>{d.name}</strong><small>{n === 0 ? "No projects" : n === 1 ? "1 project" : `${n} projects`}</small></span>
              <span className="room-card-people">{people.map((a) => <Character key={a.id} id={a.id} color={a.color} mode={modes[a.id] ?? "idle"} size={3} />)}</span>
              <span className="room-card-now" data-live={people.some((a) => isBusy(modes[a.id] ?? "")) ? "" : undefined}>{job ? <><b>{job.agent.name}</b> {job.state === "review" ? `has "${job.title}" ready` : `${stageText(job).toLowerCase()}: ${job.title}`}</> : d.scope}</span>
            </button>
          );
        })}
      </div>
      <ProjectsView data={data} />
    </div>
  );
}
