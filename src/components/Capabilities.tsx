import { useEffect, useState } from "react";
import { api } from "../api";

type Cap = {
  id: string;
  kind: string;
  name: string;
  source: string;
  department: string | null;
  description: string;
  path: string | null;
  level: "missing" | "installed" | "available" | "tested" | "working";
  evidence: string;
  checked_at: string | null;
  tested_at: string | null;
  test_result: string | null;
  requires_approval: string[];
};

const LEVEL_HELP: Record<Cap["level"], string> = {
  missing: "Not found on this machine.",
  installed: "Found on disk. Not checked to run.",
  available: "A check ran just now and succeeded.",
  tested: "A functional test succeeded and was recorded.",
  working: "Used in real work and the result was kept.",
};

const APPROVAL_LABEL: Record<string, string> = {
  external_communication: "external messages",
  publishing: "publishing",
  commit_or_push: "commit or push",
  destructive_change: "destructive changes",
  spending: "spending",
};

export function Capabilities({ showToast }: { showToast: (m: string) => void }) {
  const [caps, setCaps] = useState<Cap[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [testing, setTesting] = useState<string | null>(null);
  const [showSkills, setShowSkills] = useState(false);

  const load = () =>
    api
      .capabilitiesList()
      .then((r) => setCaps(r.capabilities))
      .catch((e) => setError(String(e)));
  useEffect(() => {
    void load();
  }, []);

  const test = async (id: string) => {
    setTesting(id);
    try {
      const r = await api.capabilityTest(id);
      showToast(r.result === "ok" ? "Test passed" : "Test failed");
      await load();
    } catch (e) {
      showToast(String(e));
    } finally {
      setTesting(null);
    }
  };

  if (error) return <div className="empty">Could not read capabilities: {error}</div>;
  if (!caps) return <div className="empty">Checking this machine…</div>;
  const skills = caps.filter((c) => c.kind === "skill");
  const others = caps.filter((c) => c.kind !== "skill");

  return (
    <div className="cap-view">
      <p className="cap-note">
        What the studio can actually use, checked on this machine. A level is only raised by evidence. Skills are method guidance given to a model, not programs. Nothing here runs without a person approving
        it: external messages, publishing, commit or push, destructive changes and spending always need a yes.
      </p>
      <div className="cap-list">
        {others.map((c) => (
          <div key={c.id} className="cap-row">
            <div className="cap-main">
              <strong>{c.name}</strong>
              <span className={`cap-level cap-${c.level}`} title={LEVEL_HELP[c.level]}>{c.level}</span>
              <span className="cap-src">{c.source}</span>
            </div>
            <div className="cap-desc">{c.description}</div>
            <div className="cap-ev">{c.evidence}{c.tested_at ? ` Last test ${c.tested_at}: ${c.test_result}.` : ""}</div>
            {c.requires_approval.length > 0 && <div className="cap-ev">Needs approval for: {c.requires_approval.map((a) => APPROVAL_LABEL[a] ?? a).join(", ")}.</div>}
            {c.id === "tool:playwright:playwright" && c.level !== "missing" && (
              <button className="btn small" disabled={testing === c.id} onClick={() => test(c.id)}>
                {testing === c.id ? "Testing…" : "Run browser test"}
              </button>
            )}
          </div>
        ))}
      </div>
      {skills.length > 0 && (
        <>
          <button className="btn ghost small" onClick={() => setShowSkills((v) => !v)}>
            {showSkills ? "Hide" : "Show"} {skills.length} Criterio design and research skills
          </button>
          {showSkills && (
            <div className="cap-list">
              {skills.map((c) => (
                <div key={c.id} className="cap-row">
                  <div className="cap-main">
                    <strong>{c.name}</strong>
                    <span className={`cap-level cap-${c.level}`} title={LEVEL_HELP[c.level]}>{c.level}</span>
                  </div>
                  <div className="cap-desc">{c.description}</div>
                </div>
              ))}
            </div>
          )}
        </>
      )}
    </div>
  );
}
