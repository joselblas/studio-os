import { useMemo } from "react";
import { isBusy, JobRow, sortJobs, Character } from "../vendor/ai-core-ui";
import { api } from "../api";
import { dayWord, isLatest, localDate, timeOf, useStudio } from "../studio-context";
import type { AgentRun } from "../types";
import { StudioView } from "../views/StudioView";

/** The studio while you talk to it: the floor with whoever is really working, what needs you, what comes next. */
export function FloorPanel({ activeRuns, workingAgentIds, agentLabels, onExpand }: { activeRuns: AgentRun[]; workingAgentIds: Set<string>; agentLabels: Record<string, string>; onExpand: () => void }) {
  const { data, execs, jobs, modes, office, openJob, go, toast } = useStudio();
  const latest = useMemo(() => new Set(execs.filter((e) => isLatest(execs, e)).map((e) => e.id)), [execs]);
  const live = sortJobs(jobs.filter((j) => j.state === "running" || j.state === "queued"));
  const waiting = jobs.filter((j) => latest.has(j.id) && j.state === "review" && !execs.find((e) => e.id === j.id)?.playbook.startsWith("video."));
  const campaign = data.agents.filter((a) => modes[a.id] === "asking" && agentLabels[a.id] === "Needs you");
  const allow = office.snap?.phase !== "discovering" ? office.snap?.actions ?? [] : [];
  const problem = office.snap?.phase === "action_required" ? office.snap.message : null;
  const today = localDate();
  const next = data.calendar.filter((e) => e.date >= today).sort((a, b) => a.date.localeCompare(b.date) || a.notes.localeCompare(b.notes)).slice(0, 3);
  const due = data.tasks.filter((t) => t.status !== "done" && t.due && t.due <= today).slice(0, 4);
  const busy = data.agents.filter((a) => isBusy(modes[a.id] ?? ""));
  const said = useMemo(() => Object.fromEntries(data.agents.filter((a) => agentLabels[a.id]).map((a) => [a.id, `${a.name}: ${agentLabels[a.id].toLowerCase()}`])), [data.agents, JSON.stringify(agentLabels)]);
  const nothing = !waiting.length && !campaign.length && !problem;

  return (
    <aside className="floor" aria-label="Studio floor">
      <div className="floor-stage">
        <StudioView compact data={data} activeRuns={activeRuns} workingAgentIds={workingAgentIds} agentModes={modes} agentLabels={said} selectedDept={null} setSelectedDept={(d) => d && go(d)} selectedAgent={null} setSelectedAgent={(a) => { const j = a && sortJobs(jobs.filter((x) => x.agent.id === a && latest.has(x.id)))[0]; if (j) openJob(j.id); else { const ag = data.agents.find((x) => x.id === a); if (ag) toast(`${ag.name}, ${ag.role}. Free now.`); } }} onReload={() => {}} showToast={toast} />
        <button className="floor-expand" onClick={onExpand}>Open the floor</button>
        <div className="floor-count" role="status">{busy.length === 0 ? "Everyone is free" : busy.length === 1 ? `${busy[0].name} is working` : `${busy.length} working: ${busy.map((b) => b.name).slice(0, 4).join(", ")}`}</div>
      </div>
      <div className="floor-lists">
        {live.length > 0 && (
          <section><h2>Working now</h2>{live.map((j) => <JobRow key={j.id} job={j} onOpen={() => openJob(j.id)} onStop={() => void api.execCancel(j.id)} />)}</section>
        )}
        <section>
          <h2>Needs you</h2>
          {problem && <p className="floor-line">{problem} <button onClick={() => void api.officeRediscover()}>Check again</button></p>}
          {waiting.slice(0, 5).map((j) => <JobRow key={j.id} job={j} onOpen={() => openJob(j.id)} />)}
          {campaign.map((a) => <button key={a.id} className="floor-ask" onClick={() => go("video")}><Character id={a.id} color={a.color} mode="asking" size={2} /><span><b>{a.name}</b> has a campaign waiting for your OK</span></button>)}
          {nothing && <p className="floor-line quiet">Nothing. Finished work will show up here.</p>}
          {allow.length > 0 && (
            <details className="floor-allow">
              <summary>{allow.length} stronger helper{allow.length > 1 ? "s" : ""} you could allow</summary>
              {allow.map((a) => <p key={a.id}>{a.detail} <button onClick={() => api.officeAllowExecutor(a.executor ?? a.id, true).then(() => { office.refresh(); toast("Allowed. Atlas is testing it with one question."); }, (e) => toast(String(e), true))}>Allow</button></p>)}
            </details>
          )}
        </section>
        {(next.length > 0 || due.length > 0) && (
          <section>
            <h2>Coming up</h2>
            {due.map((t) => <button key={t.id} className="floor-row" onClick={() => go("agenda")}><time data-late={t.due! < today ? "" : undefined}>{dayWord(t.due!)}</time><span>{t.title}</span></button>)}
            {next.map((e) => <button key={e.id} className="floor-row" onClick={() => go("agenda")}><time>{dayWord(e.date)} {timeOf(e.notes)}</time><span>{e.title}</span></button>)}
          </section>
        )}
      </div>
    </aside>
  );
}
