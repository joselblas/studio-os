import { useEffect, useState } from "react";
import { AskBar } from "../vendor/ai-core-ui";
import { api } from "../api";
import { isLatest, useStudio } from "../studio-context";
import { JobCard } from "./JobCard";
import { ModelChoice, type Needs } from "./ModelChoice";

type Playbook = { id: string; title: string; summary: string; needs_input: boolean; blockers: string[] };

/** What the room has made, newest first, and its ready-made jobs as buttons. */
export function WorkPanel({ department, projectId }: { department: string; projectId: string | null }) {
  const { execs, toast, reloadExecs } = useStudio();
  const [playbooks, setPlaybooks] = useState<Playbook[]>([]);
  const [picked, setPicked] = useState<Playbook | null>(null);
  const [needs, setNeeds] = useState<{ pb: Playbook; request: string; n: Needs } | null>(null);
  useEffect(() => {
    api.execPlaybooks(department, projectId).then((p) => setPlaybooks((p as Playbook[]).filter((x) => !x.id.startsWith("video.")))).catch(() => {});
  }, [department, projectId]);

  const start = async (pb: Playbook, request: string, model?: string) => {
    try {
      const r = await api.execStart(pb.id, projectId, request, model);
      if (r.needs_model_approval) setNeeds({ pb, request, n: r.needs_model_approval });
      else { setNeeds(null); setPicked(null); reloadExecs(); }
    } catch (e) {
      toast(String(e), true);
      throw e;
    }
  };
  const mine = execs.filter((e) => e.department === department && (!projectId || e.project_id === projectId || !e.project_id) && isLatest(execs, e));
  return (
    <div className="view work">
      {playbooks.length > 0 && (
        <div className="work-ready">
          {playbooks.map((p) => (
            <button key={p.id} className="suggest" disabled={p.blockers.length > 0} title={p.blockers.join(" ") || p.summary} aria-pressed={picked?.id === p.id}
              onClick={() => { setNeeds(null); if (p.needs_input) setPicked(picked?.id === p.id ? null : p); else void start(p, "").catch(() => {}); }}>
              {p.title}{p.blockers.length > 0 && <small>{p.blockers[0]}</small>}
            </button>
          ))}
        </div>
      )}
      {picked && <AskBar key={picked.id} autoFocus onSend={(t) => start(picked, t)} placeholder={picked.id === "web.inspect" ? "https://example.com" : picked.id === "design.skill_review" ? "Paste the material or a link, and name the skill if you want one" : "What is it about?"} />}
      {needs && <ModelChoice needs={needs.n} onPick={(m) => start(needs.pb, needs.request, m).catch(() => {})} />}
      {mine.length === 0 ? <div className="empty-state">Nothing made here yet. Ask for it in the chat and it will appear here.</div> : mine.slice(0, 40).map((e) => <JobCard key={e.id} id={e.id} />)}
    </div>
  );
}
