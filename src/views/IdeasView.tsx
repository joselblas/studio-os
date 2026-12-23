import { api } from "../api";
import { useStudio } from "../studio-context";
import type { Bootstrap, Idea } from "../types";
import { Icon } from "../components/Icon";

interface Props {
  data: Bootstrap;
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

const STATUS_FLOW: Record<string, string> = {
  spark: "exploring",
  exploring: "parked",
  parked: "spark",
};

const STATUS_COLOR: Record<string, string> = {
  spark: "var(--st-warn)",
  exploring: "var(--st-plan)",
  parked: "var(--st-idle)",
};

export function IdeasView({ data, onReload, showToast }: Props) {
  const { ask } = useStudio();

  const cycle = async (idea: Idea) => {
    await api.updateIdea({ id: idea.id, status: STATUS_FLOW[idea.status] ?? "spark" });
    await onReload();
  };

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Ideas</div>
          <div className="view-subtitle">Creative backlog · {data.ideas.length} sparks</div>
        </div>
        <button className="btn primary" onClick={() => ask("Idea: ")}>
          <Icon name="plus" size={14} /> New idea
        </button>
      </div>

      {data.ideas.length === 0 ? (
        <div className="empty-state">
          <div className="big"><Icon name="ideas" size={28} /></div>
          <div>The idea wall is empty. Capture the first spark.</div>
        </div>
      ) : (
        <div className="grid cols-3">
          {data.ideas.map((idea) => (
            <div className="card" key={idea.id} style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                <div style={{ fontWeight: 700, fontSize: 14.5, lineHeight: 1.3 }}>{idea.title}</div>
                {idea.is_sample && <span className="badge sample">sample</span>}
              </div>
              {idea.body && (
                <div style={{ color: "var(--text-dim)", fontSize: 12.5, lineHeight: 1.5 }}>{idea.body}</div>
              )}
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                {idea.tags.split(",").filter(Boolean).map((t) => (
                  <span className="badge" key={t}>#{t.trim()}</span>
                ))}
              </div>
              <div style={{ display: "flex", gap: 8, marginTop: "auto" }}>
                <button
                  className="btn small"
                  style={{ color: STATUS_COLOR[idea.status] }}
                  onClick={() => cycle(idea)}
                  title="Click to cycle status"
                >
                  <span className="dot" style={{ width: 7, height: 7, borderRadius: 4, background: STATUS_COLOR[idea.status], display: "inline-block" }} />
                  {idea.status}
                </button>
                <button
                  className="btn ghost small danger"
                  onClick={async () => {
                    if (confirm(`Delete idea "${idea.title}"?`)) {
                      await api.deleteIdea(idea.id);
                      await onReload();
                      showToast("Idea deleted");
                    }
                  }}
                >
                  <Icon name="trash" size={12} />
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
