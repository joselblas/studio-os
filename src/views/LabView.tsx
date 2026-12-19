import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";

/* eslint-disable @typescript-eslint/no-explicit-any */
type Tab = "overview" | "models" | "run" | "results" | "history";

const STATE_COLOR: Record<string, string> = {
  ok: "var(--green)",
  available: "var(--green)",
  completed: "var(--green)",
  fail: "var(--red)",
  failed: "var(--red)",
  timeout: "var(--red)",
  provider_unreachable: "var(--red)",
  provider_unavailable: "var(--red)",
  not_available: "var(--red)",
  running: "var(--blue)",
  queued: "var(--text-dim)",
  listed: "var(--accent)",
  untested: "var(--text-faint)",
  not_required: "var(--text-faint)",
  blocked: "var(--red)",
};

function Pill({ s, text }: { s: string; text?: string }) {
  const c = STATE_COLOR[s] ?? "var(--text-dim)";
  return (
    <span className="badge" style={{ color: c }}>
      <span className="dot" />
      {text ?? s.replace(/_/g, " ")}
    </span>
  );
}

function ms(n?: number | null) {
  if (n == null) return "—";
  return n >= 10000 ? `${(n / 1000).toFixed(0)} s` : n >= 1000 ? `${(n / 1000).toFixed(1)} s` : `${Math.round(n)} ms`;
}
function pct(n?: number | null) {
  return n == null ? "—" : `${n.toFixed(0)}`;
}
function srcColor(src: string) {
  if (src.startsWith("measured")) return "var(--green)";
  if (src.startsWith("provider")) return "var(--blue)";
  if (src.startsWith("estimated")) return "var(--accent)";
  return "var(--text-faint)";
}
function srcLabel(src: string) {
  return src.split(" ")[0].replace(/[(:]/g, "");
}
function fmtVal(k: string, v: any) {
  if (v == null) return "—";
  if (k.endsWith("_ms")) return ms(v);
  if (k.endsWith("_bytes")) return `${(v / 1073741824).toFixed(2)} GB`;
  if (k === "tokens_per_s") return `${Number(v).toFixed(1)} tok/s`;
  if (k === "cost") return `$${Number(v).toFixed(4)}`;
  return String(v);
}

export function LabView({ showToast }: { showToast: (m: string, e?: boolean) => void }) {
  const [tab, setTab] = useState<Tab>("overview");
  const [ov, setOv] = useState<any>(null);
  const [live, setLive] = useState<Record<string, any>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [diag, setDiag] = useState<Record<string, any>>({});
  const [pickedModels, setPickedModels] = useState<string[]>([]);
  const [pickedScen, setPickedScen] = useState<string[]>(["A", "D"]);
  const [reps, setReps] = useState(1);
  const [detailId, setDetailId] = useState<string | null>(null);
  const [rayito, setRayito] = useState<any>(null);
  const detailRef = useRef<string | null>(null);
  detailRef.current = detailId;

  const refresh = useCallback(async () => {
    try {
      setOv(await api.labOverview(detailRef.current ?? undefined));
    } catch (e) {
      showToast(String(e), true);
    }
  }, [showToast]);

  useEffect(() => {
    refresh();
  }, [refresh, detailId]);

  useEffect(() => {
    const un = listen<any>("lab://update", (ev) => {
      const u = ev.payload;
      if (u.run_id) setLive((p) => ({ ...p, [u.run_id]: { ...(p[u.run_id] ?? {}), ...u, ts: Date.now() } }));
      if (u.status !== "running") refresh();
    });
    const t = window.setInterval(() => refresh(), 4000);
    return () => {
      un.then((f) => f());
      window.clearInterval(t);
    };
  }, [refresh]);

  const models: any[] = ov?.models ?? [];
  const runs: any[] = ov?.runs ?? [];
  const active = runs.filter((r) => r.status === "running" || r.status === "queued");

  const act = async (key: string, fn: () => Promise<any>, okMsg?: string) => {
    setBusy(key);
    try {
      const r = await fn();
      if (okMsg) showToast(okMsg);
      await refresh();
      return r;
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setBusy(null);
    }
  };

  if (!ov) return <div className="view"><div className="view-subtitle">Opening the laboratory…</div></div>;

  const toggle = (arr: string[], v: string, set: (a: string[]) => void) =>
    set(arr.includes(v) ? arr.filter((x) => x !== v) : [...arr, v]);

  const detail = detailId ? runs.find((r) => r.id === detailId) : null;

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">AI Model TestSuite</div>
          <div className="view-subtitle">AI / Research &amp; Development · evaluate which model should get which task</div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button className="btn" disabled={busy === "disc"} onClick={() => act("disc", api.labDiscover, "Discovery complete")}>
            {busy === "disc" ? "Discovering…" : "Discover models"}
          </button>
        </div>
      </div>

      <div className="lab-tabs">
        {(["overview", "models", "run", "results", "history"] as Tab[]).map((t) => (
          <button key={t} className={`lab-tab ${tab === t ? "active" : ""}`} onClick={() => setTab(t)}>
            {t === "run" ? "Run & monitor" : t[0].toUpperCase() + t.slice(1)}
            {t === "run" && active.length > 0 ? ` (${active.length})` : ""}
          </button>
        ))}
      </div>

      {tab === "overview" && (
        <>
          <div className="stats-row">
            <Stat label="Registered models" value={ov.counts.models} hint={`${ov.counts.available} verified available, ${ov.counts.listed} listed only`} />
            <Stat label="Running / queued" value={`${ov.counts.running} / ${ov.counts.queued}`} hint="sequential, one provider call at a time" />
            <Stat label="Completed runs" value={ov.counts.completed} hint="persisted in Studio OS database" />
            <Stat label="Failed runs" value={ov.counts.failed} hint="errors and timeouts, scored honestly" />
          </div>
          <div className="grid cols-2" style={{ marginTop: 16 }}>
            <div className="card">
              <h4 className="lab-h">Rayito (local inference)</h4>
              <div className="lab-note">{ov.rayito_url} · MacBook Pro M2 Pro 16 GB. Maxi runs Studio OS and the tools; Rayito only runs inference.</div>
              <div style={{ display: "flex", gap: 8, margin: "10px 0" }}>
                <button className="btn primary small" disabled={busy === "ray"} onClick={async () => setRayito(await act("ray", api.labCheckRayito))}>
                  {busy === "ray" ? "Testing Rayito…" : "Test Rayito connectivity"}
                </button>
              </div>
              {rayito && <RayitoReport r={rayito} />}
              {!rayito && models.filter((m) => m.provider === "rayito").map((m) => (
                <div className="mini-row" key={m.id}><span>{m.display_name}</span><Pill s={m.availability} /></div>
              ))}
            </div>
            <div className="card">
              <h4 className="lab-h">Budgets and safety</h4>
              <ul className="lab-list">
                <li>Paid overages: never enabled by Studio OS.</li>
                <li>Only models recognised as free (or local) can be queued; no silent substitution.</li>
                <li>Remote runs this session: {ov.counts.session_remote_runs} / {ov.usage.session_remote_cap}.</li>
                <li>Daily quota: {ov.usage.daily_limit}.</li>
                <li>Remote benchmarks use synthetic fixtures only; no repository or credential is sent.</li>
                <li>Scoring weights: {ov.weights.map((w: any) => `${w.criterion.replace("_", " ")} ${w.weight}%`).join(", ")}.</li>
              </ul>
              <h4 className="lab-h" style={{ marginTop: 12 }}>Usage by model and day</h4>
              {ov.usage.by_model_day.length === 0 && <div className="lab-note">No runs yet.</div>}
              {ov.usage.by_model_day.slice(0, 8).map((u: any, i: number) => (
                <div className="mini-row" key={i}>
                  <span>{u.model}</span>
                  <span className="meta">{u.day} · {u.runs} runs · {u.tokens_out ?? "—"} out tok · cost {u.cost == null ? "n/a" : `$${u.cost}`}</span>
                </div>
              ))}
            </div>
          </div>
          <div className="card" style={{ marginTop: 16 }}>
            <h4 className="lab-h">Latest comparison</h4>
            <CompareTable ov={ov} onOpen={(id) => { setDetailId(id); setTab("history"); }} />
          </div>
        </>
      )}

      {tab === "models" && (
        <div className="grid cols-2">
          {models.map((m) => (
            <div className="card" key={m.id}>
              <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                <div>
                  <div style={{ fontWeight: 700 }}>{m.display_name}</div>
                  <div className="lab-note">{m.id}</div>
                </div>
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap", justifyContent: "flex-end" }}>
                  <span className="badge">{m.locality}</span>
                  <Pill s={m.availability} />
                </div>
              </div>
              <div className="lab-note" style={{ margin: "8px 0" }}>{m.availability_detail}</div>
              <KV k="Context window" v={m.context_window ? `${m.context_window.toLocaleString()} tokens (provider-reported)` : "unavailable"} />
              <KV k="Pricing" v={m.pricing?.free ? `free · ${m.pricing.source}` : "unavailable"} />
              <KV k="Verified capabilities" v={verifiedCaps(m)} />
              <KV k="Privacy" v={m.privacy} />
              <KV k="Last successful test" v={m.last_success ?? "never"} />
              <KV k="Limitations" v={m.limitations || "—"} />
              {m.blocked_reason && <div className="lab-warn">{m.blocked_reason}</div>}
              <DiagStates d={diag[m.id] ?? (m.diagnostics?.checked_at ? m.diagnostics : null)} />
              <div style={{ display: "flex", gap: 8, marginTop: 10 }}>
                <button className="btn small" disabled={busy === `chk-${m.id}`} onClick={async () => {
                  const d = await act(`chk-${m.id}`, () => api.labCheckModel(m.id));
                  if (d) setDiag((p) => ({ ...p, [m.id]: d }));
                }}>
                  {busy === `chk-${m.id}` ? "Checking…" : "Check connection + inference"}
                </button>
                <button className="btn small" onClick={() => { setPickedModels((p) => (p.includes(m.id) ? p : [...p, m.id])); setTab("run"); }}>
                  Select for benchmark
                </button>
              </div>
            </div>
          ))}
        </div>
      )}

      {tab === "run" && (
        <>
          <div className="card">
            <h4 className="lab-h">Benchmark controls</h4>
            <div className="lab-note">Every selected model gets identical instructions, fixtures and acceptance checks, each from a freshly reset fixture. The model you select is the model that runs; nothing is substituted.</div>
            <div className="lab-cols">
              <div>
                <div className="lab-sub">Models</div>
                {models.filter((m) => m.free && !m.blocked_reason && ["available", "listed"].includes(m.availability)).map((m) => (
                  <label className="lab-check" key={m.id}>
                    <input type="checkbox" checked={pickedModels.includes(m.id)} onChange={() => toggle(pickedModels, m.id, setPickedModels)} />
                    {m.display_name} <span className="meta">{m.locality}{m.availability === "listed" ? " · not yet verified" : ""}</span>
                  </label>
                ))}
              </div>
              <div>
                <div className="lab-sub">Scenarios</div>
                {ov.scenarios.map((s: any) => (
                  <label className="lab-check" key={s.id}>
                    <input type="checkbox" checked={pickedScen.includes(s.id)} onChange={() => toggle(pickedScen, s.id, setPickedScen)} />
                    Test {s.id} · {s.name} <span className="meta">{s.requires_tools ? "tools" : "no tools"} · fixture {s.fixture_hash.slice(0, 8)}</span>
                  </label>
                ))}
                <div className="lab-sub" style={{ marginTop: 10 }}>Repetitions</div>
                <select value={reps} onChange={(e) => setReps(Number(e.target.value))} style={{ width: 90 }}>
                  {[1, 2, 3, 5].map((n) => <option key={n}>{n}</option>)}
                </select>
              </div>
            </div>
            <button
              className="btn primary"
              disabled={!pickedModels.length || !pickedScen.length || busy === "run"}
              onClick={() => act("run", () => api.labRun(pickedModels, pickedScen, reps), `Queued ${pickedModels.length * pickedScen.length * reps} run(s)`)}
            >
              Run benchmark{pickedModels.length > 1 ? " comparison" : ""} ({pickedModels.length * pickedScen.length * reps} runs)
            </button>
          </div>
          <div className="card" style={{ marginTop: 16 }}>
            <h4 className="lab-h">Live monitor</h4>
            {active.length === 0 && <div className="lab-note">Nothing running. The queue executes sequentially.</div>}
            {active.map((r) => {
              const l = live[r.id] ?? {};
              return (
                <div className="lab-live" key={r.id}>
                  <div style={{ display: "flex", justifyContent: "space-between" }}>
                    <b>{r.model_ref}</b>
                    <span><Pill s={r.status} /> Test {r.scenario}</span>
                  </div>
                  {r.status === "running" && (
                    <div className="lab-note">
                      {l.progress ?? "starting"} · elapsed {ms(l.elapsed_ms)} · {l.model_calls ?? 0} model calls · {l.tool_calls ?? 0} tool calls · tokens in/out {l.tokens_in ?? "—"}/{l.tokens_out ?? "—"}
                      {l.error ? ` · error: ${l.error}` : ""}
                    </div>
                  )}
                  <button className="btn small danger" onClick={() => act(`c-${r.id}`, () => api.labCancel(r.id), "Cancelled")}>Cancel</button>
                </div>
              );
            })}
          </div>
        </>
      )}

      {tab === "results" && <Results ov={ov} onOpen={(id) => { setDetailId(id); setTab("history"); }} />}

      {tab === "history" && (
        <div className="grid" style={{ gridTemplateColumns: detail ? "minmax(260px, 1fr) 2fr" : "1fr" }}>
          <div className="card" style={{ maxHeight: "74vh", overflow: "auto" }}>
            <h4 className="lab-h">Run history ({runs.length})</h4>
            {runs.map((r) => (
              <button type="button" key={r.id} className={`mini-row lab-run ${detailId === r.id ? "sel" : ""}`} onClick={() => setDetailId(r.id)}>
                <span>
                  <b>{r.model_ref.split("/")[1]}</b> · Test {r.scenario} · #{r.rep}
                  <div className="lab-note">{r.queued_at}</div>
                </span>
                <span style={{ textAlign: "right" }}>
                  <Pill s={r.status} />
                  <div className="meta">{r.score != null ? `${pct(r.review?.override_score ?? r.score)}/100` : "—"}{r.review ? ` · ${r.review.verdict}` : ""}</div>
                </span>
              </button>
            ))}
          </div>
          {detail && <RunDetail run={detail} onReview={async (v, c, o) => { await act("rev", () => api.labReview(detail.id, v, c, o), "Review saved"); }} />}
        </div>
      )}
    </div>
  );
}

function verifiedCaps(m: any): string {
  const c = m.capabilities ?? {};
  const out: string[] = [];
  if (c.structured_tool_calling) out.push(`structured tool calls: ${c.structured_tool_calling.value ? "yes" : "NO"} (measured ${String(c.structured_tool_calling.date).slice(0, 10)})`);
  if (c.ollama_capabilities) out.push(`provider-reported: ${(c.ollama_capabilities.value ?? []).join(", ")}`);
  if (c.parameter_size) out.push(`${c.parameter_size} ${c.quantization ?? ""}`.trim());
  return out.length ? out.join(" · ") : "none verified yet";
}

function Stat({ label, value, hint }: { label: string; value: any; hint: string }) {
  return (
    <div className="stat-card">
      <div className="label">{label}</div>
      <div className="value">{value}</div>
      <div className="hint">{hint}</div>
    </div>
  );
}
function KV({ k, v }: { k: string; v: string }) {
  return (
    <div className="lab-kv">
      <span>{k}</span>
      <span>{v}</span>
    </div>
  );
}

function DiagStates({ d }: { d: any }) {
  if (!d || d.error) return d?.error ? <div className="lab-warn">{d.error}</div> : null;
  const rows: [string, string][] = [
    ["Provider reachable", "reachable"],
    ["Authentication", "authentication"],
    ["Model available", "model_available"],
    ["Inference", "inference"],
    ["Tool calling", "tool_calling"],
    ["Agent execution", "agent_execution"],
  ];
  return (
    <div className="lab-diag">
      <div className="lab-sub">Diagnostics · {d.checked_at}</div>
      {rows.map(([label, key]) => (
        <div className="lab-kv" key={key} title={d[key]?.detail}>
          <span>{label}</span>
          <span style={{ display: "flex", gap: 6, alignItems: "center", justifyContent: "flex-end" }}>
            <span className="lab-note" style={{ maxWidth: 260, textAlign: "right" }}>{d[key]?.detail ?? ""}</span>
            <Pill s={d[key]?.status ?? "untested"} />
          </span>
        </div>
      ))}
      {d.resident && <div className="lab-note">Resident on Rayito: {(d.resident.size_bytes / 1073741824).toFixed(2)} GB, context {d.resident.context_length} ({d.resident.source})</div>}
      {(d.troubleshooting ?? []).map((t: string, i: number) => <div className="lab-warn" key={i}>{t}</div>)}
    </div>
  );
}

function RayitoReport({ r }: { r: any }) {
  const d = r.discovery?.rayito ?? {};
  return (
    <div>
      <div className="mini-row">
        <span>Endpoint</span>
        <Pill s={d.reachable ? "ok" : "fail"} text={d.reachable ? `reachable · Ollama ${d.version}` : "unreachable"} />
      </div>
      {d.error && <div className="lab-warn">{String(d.error)}</div>}
      {Object.entries(r.models ?? {}).map(([id, dg]: any) => (
        <div key={id} style={{ marginTop: 8 }}>
          <b>{id}</b>
          <DiagStates d={dg} />
        </div>
      ))}
    </div>
  );
}

function CompareTable({ ov, onOpen }: { ov: any; onOpen: (id: string) => void }) {
  const cells: any[] = ov.leaderboard.cells;
  const modelsInCells = Array.from(new Set(cells.map((c) => c.model)));
  if (!cells.length) return <div className="lab-note">No finished runs yet. Run Test A and Test D on a local and a remote model from “Run &amp; monitor”.</div>;
  return (
    <table className="lab-table">
      <thead>
        <tr>
          <th>Test</th>
          {modelsInCells.map((m) => <th key={m}>{m}</th>)}
        </tr>
      </thead>
      <tbody>
        {ov.scenarios.map((s: any) => (
          <tr key={s.id}>
            <td>{s.id} · {s.name}</td>
            {modelsInCells.map((m) => {
              const c = cells.find((x) => x.model === m && x.scenario === s.id);
              if (!c) return <td key={m} className="meta">not run</td>;
              const run = ov.runs.find((r: any) => r.model_ref === m && r.scenario === s.id);
              return (
                <td key={m} onClick={() => run && onOpen(run.id)} style={{ cursor: "pointer" }}>
                  <div className="lab-bar"><div style={{ width: `${c.mean_score}%`, background: c.mean_score >= 70 ? "var(--green)" : c.mean_score >= 40 ? "var(--accent)" : "var(--red)" }} /></div>
                  <b>{pct(c.mean_score)}</b>/100 <span className="meta">n={c.runs}{c.runs > 1 ? ` (${pct(c.min_score)}–${pct(c.max_score)})` : ""} · {ms(c.mean_wall_ms)} · {c.mean_tokens_out != null ? `${Math.round(c.mean_tokens_out)} out tok` : "tokens n/a"} · {c.mean_tool_calls != null ? c.mean_tool_calls.toFixed(0) : "—"} tool calls</span>
                </td>
              );
            })}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Results({ ov, onOpen }: { ov: any; onOpen: (id: string) => void }) {
  const lb = ov.leaderboard;
  const [filter, setFilter] = useState("");
  const hl = lb.highlights;
  const line = (label: string, h: any, f: (h: any) => string) => (
    <div className="mini-row"><span>{label}</span><span className="meta">{h ? `${h.model} — ${f(h)}` : "no evidence yet"}</span></div>
  );
  return (
    <>
      <Intelligence intel={ov.intelligence} filter={filter} />
      <div className="card" style={{ marginTop: 16 }}>
        <h4 className="lab-h">Highlights (evidence-limited)</h4>
        {line("Fastest (among models averaging 70+)", hl.fastest_among_scoring_70_plus, (h) => `${ms(h.value)} on Test ${h.scenario}, n=${h.runs}`)}
        {line("Most reliable (completion rate)", hl.most_reliable, (h) => `${(h.value * 100).toFixed(0)}% on Test ${h.scenario}, n=${h.runs}`)}
        {line("Best tool use (Test D)", hl.best_tool_use && { model: hl.best_tool_use.model, ...hl.best_tool_use }, (h) => `mean ${pct(h.mean_score)}, n=${h.runs}`)}
        {line("Best local", hl.best_local && Object.keys(hl.best_local).length ? hl.best_local : null, (h) => `mean ${pct(h.mean_score)} on Test ${h.scenario}, n=${h.runs}`)}
        {line("Best remote free", hl.best_remote_free && Object.keys(hl.best_remote_free).length ? hl.best_remote_free : null, (h) => `mean ${pct(h.mean_score)} on Test ${h.scenario}, n=${h.runs}`)}
        <div style={{ marginTop: 10 }}>
          <input placeholder="Filter by model / provider" value={filter} onChange={(e) => setFilter(e.target.value)} style={{ maxWidth: 280 }} />
        </div>
      </div>
      <div className="card" style={{ marginTop: 16 }}>
        <h4 className="lab-h">Model x test comparison</h4>
        <CompareTable ov={ov} onOpen={onOpen} />
      </div>
    </>
  );
}

function RunDetail({ run, onReview }: { run: any; onReview: (v: string, c: string, o: number | null) => Promise<void> }) {
  const [comment, setComment] = useState("");
  const [override, setOverride] = useState("");
  const sd = run.score_detail ?? {};
  const crit = sd.criteria ?? {};
  const metrics = run.metrics ?? {};
  const loaded = run.trace != null;
  const mKeys = useMemo(() => Object.keys(metrics), [metrics]);
  return (
    <div className="card" style={{ maxHeight: "74vh", overflow: "auto" }}>
      <div style={{ display: "flex", justifyContent: "space-between" }}>
        <div>
          <h4 className="lab-h">{run.model_ref} · Test {run.scenario} · run #{run.rep}</h4>
          <div className="lab-note">{run.started_at ?? run.queued_at} · harness {run.config?.harness} · fixture {String(run.config?.fixture_hash).slice(0, 8)} · retries {run.retries}</div>
        </div>
        <div style={{ textAlign: "right" }}>
          <Pill s={run.status} />
          <div style={{ fontSize: 22, fontWeight: 700 }}>{run.score != null ? `${pct(run.score)}/100` : "—"}</div>
        </div>
      </div>
      {run.error && <div className="lab-warn">{run.error}</div>}
      {run.config?.context_note && <div className="lab-note">Context: {run.config.context_note}</div>}
      {metrics.context_warning && <div className="lab-warn">{metrics.context_warning.value}</div>}

      <div className="lab-sub">Score breakdown (traceable to evidence)</div>
      {Object.entries(crit).map(([k, v]: any) => (
        <div className="lab-kv" key={k}>
          <span>{k.replace("_", " ")} · weight {v.weight}%</span>
          <span style={{ textAlign: "right" }}>{v.applicable ? `${(v.score * 100).toFixed(0)}%` : "n/a"}<div className="lab-note">{v.evidence}</div></span>
        </div>
      ))}

      <div className="lab-sub">Acceptance checks (verified independently of the model)</div>
      {(run.checks ?? []).map((c: any) => (
        <div className="lab-kv" key={c.id}>
          <span><Pill s={c.pass ? "ok" : "fail"} text={c.pass ? "pass" : "FAIL"} /> {c.label} <span className="meta">[{c.category}]</span></span>
          <span className="lab-note" style={{ textAlign: "right", maxWidth: 320 }}>{c.evidence}</span>
        </div>
      ))}

      <div className="lab-sub">Metrics and where each came from</div>
      {mKeys.filter((k) => metrics[k] && "source" in metrics[k]).map((k) => (
        <div className="lab-kv" key={k} title={metrics[k].source}>
          <span>{k.replace(/_/g, " ")}</span>
          <span>
            {fmtVal(k, metrics[k].value)}{" "}
            <span className="badge" style={{ color: srcColor(metrics[k].source) }}>{srcLabel(metrics[k].source)}</span>
          </span>
        </div>
      ))}

      {loaded && (
        <>
          <div className="lab-sub">Execution trace ({run.trace.length} executed tool calls)</div>
          {run.trace.length === 0 && <div className="lab-note">No tool was executed.{run.metrics?.text_tool_calls?.value > 0 ? " The model printed tool-call JSON as plain text, which earns no tool credit." : ""}</div>}
          {run.trace.map((t: any, i: number) => (
            <div className="lab-trace" key={i}>
              <div><b>{t.tool}</b> <Pill s={t.status === "completed" ? "ok" : "fail"} text={t.status} /> {t.placeholder_args && <span className="badge" style={{ color: "var(--red)" }}>placeholder args</span>} <span className="meta">{ms(t.duration_ms)}</span></div>
              <pre>{JSON.stringify(t.input)}</pre>
              <pre>{String(t.output).slice(0, 800)}</pre>
            </div>
          ))}
          <div className="lab-sub">Final message</div>
          <pre className="lab-pre">{run.final_text || "(empty)"}</pre>
          {Object.keys(run.artifacts ?? {}).length > 0 && (
            <>
              <div className="lab-sub">Files created or changed by the model</div>
              {Object.entries(run.artifacts).map(([p, c]: any) => (
                <details key={p}><summary>{p}</summary><pre className="lab-pre">{c}</pre></details>
              ))}
            </>
          )}
        </>
      )}
      {!loaded && <div className="lab-note">Loading trace…</div>}

      <div className="lab-sub">Human review (kept separate from the automatic score)</div>
      {run.review && <div className="lab-note">Latest: {run.review.verdict}{run.review.override_score != null ? ` · override ${run.review.override_score}` : ""} · {run.review.comment}</div>}
      <textarea placeholder="Comment (required when overriding the score)" value={comment} onChange={(e) => setComment(e.target.value)} rows={2} />
      <div style={{ display: "flex", gap: 8, marginTop: 8, alignItems: "center" }}>
        <input placeholder="Override score 0-100" value={override} onChange={(e) => setOverride(e.target.value)} style={{ width: 160 }} />
        <button className="btn small" onClick={() => onReview("accept", comment, override ? Number(override) : null)}>Accept</button>
        <button className="btn small danger" onClick={() => onReview("reject", comment, override ? Number(override) : null)}>Reject</button>
      </div>
    </div>
  );
}

const EVIDENCE_COLOR: Record<string, string> = { supported: "var(--green)", provisional: "var(--accent)", insufficient: "var(--red)", no_data: "var(--text-faint)", fair: "var(--green)", indicative: "var(--accent)" };
const rate = (n?: number | null) => (n == null ? "unavailable" : `${(n * 100).toFixed(0)}%`);

function Intelligence({ intel, filter }: { intel: any; filter: string }) {
  if (!intel) return null;
  const cmp: any[] = intel.round_comparison.filter((c: any) => !filter || c.model.includes(filter));
  const multi = cmp.filter((c) => c.rounds.length > 1);
  return (
    <>
      <div className="card">
        <h4 className="lab-h">Model Intelligence: which model for which task</h4>
        <div className="lab-note">{intel.method}</div>
        {intel.tasks.map((t: any) => (
          <div key={t.scenario} className="lab-cat">
            <div style={{ display: "flex", justifyContent: "space-between", gap: 10 }}>
              <b>{t.name} (Test {t.scenario})</b>
              <span className="badge" style={{ color: EVIDENCE_COLOR[t.status] }}>{t.status.replace("_", " ")}</span>
            </div>
            <div className="lab-note">
              {t.recommended ? <>Recommended: <b>{t.recommended}</b>{t.lead_gap != null ? ` (lead ${t.lead_gap.toFixed(1)} points over next)` : ""}. </> : "No recommendation. "}
              {t.note}
            </div>
            {t.ranking.filter((x: any) => !filter || x.model.includes(filter)).map((x: any, i: number) => (
              <div className="mini-row" key={x.model}>
                <span>{i + 1}. {x.model} <span className="lab-note">({x.locality})</span></span>
                <span className="meta">
                  mean {pct(x.mean_score)}/100 · n={x.runs} ({x.evidence}) · completed {rate(x.completion_rate)} · tools OK {rate(x.tool_reliability)} · {ms(x.mean_wall_ms)} · cost {x.cost_total == null ? "unavailable" : `$${x.cost_total.toFixed(4)} (${x.cost_source})`}
                </span>
              </div>
            ))}
          </div>
        ))}
      </div>
      {intel.blocked.length > 0 && (
        <div className="card" style={{ marginTop: 16 }}>
          <h4 className="lab-h">Blocked by the provider (not counted against the model)</h4>
          {intel.blocked.map((b: any, i: number) => (
            <div className="mini-row" key={i}>
              <span>{b.model} · Test {b.scenario} · round {b.round}</span>
              <span className="meta">{b.reason}</span>
            </div>
          ))}
        </div>
      )}
      <div className="card" style={{ marginTop: 16 }}>
        <h4 className="lab-h">Per model overall</h4>
        <table className="lab-table">
          <thead><tr><th>Model</th><th>Where</th><th>Runs</th><th>Evidence</th><th>Mean score</th><th>Completion</th><th>Tool reliability</th><th>Mean time</th><th>Cost</th></tr></thead>
          <tbody>
            {intel.models.filter((m: any) => !filter || m.model.includes(filter)).map((m: any) => (
              <tr key={m.model}>
                <td>{m.model}</td><td>{m.locality}</td><td>{m.runs}</td>
                <td><span style={{ color: EVIDENCE_COLOR[m.evidence] }}>{m.evidence}</span></td>
                <td>{pct(m.mean_score)}</td><td>{rate(m.completion_rate)}</td><td>{rate(m.tool_reliability)} ({m.tool_calls} calls)</td>
                <td>{ms(m.mean_wall_ms)}</td><td>{m.cost_total == null ? "unavailable" : `$${m.cost_total.toFixed(4)}`}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {intel.models.length === 0 && <div className="lab-note">No benchmark runs yet.</div>}
      </div>
      <div className="card" style={{ marginTop: 16 }}>
        <h4 className="lab-h">Round comparison (current round: {intel.current_round})</h4>
        {multi.length === 0 ? (
          <div className="lab-note">No model x test has been measured in more than one round yet. Round 1 is the historical baseline.</div>
        ) : (
          <table className="lab-table">
            <thead><tr><th>Model</th><th>Test</th><th>Round</th><th>n</th><th>Score</th><th>Completion</th><th>Tools OK</th><th>Time</th></tr></thead>
            <tbody>
              {multi.flatMap((c) => c.rounds.map((r: any, i: number) => (
                <tr key={`${c.model}${c.scenario}${r.round}`}>
                  <td>{i === 0 ? c.model : ""}</td><td>{i === 0 ? c.scenario : ""}</td><td>{r.round}</td><td>{r.runs}</td>
                  <td>{pct(r.mean_score)}</td><td>{rate(r.completion_rate)}</td><td>{rate(r.tool_reliability)}</td><td>{ms(r.mean_wall_ms)}</td>
                </tr>
              )))}
            </tbody>
          </table>
        )}
        <div className="lab-note" style={{ marginTop: 8 }}>
          Round-2-only results (no baseline): {cmp.filter((c) => c.rounds.length === 1 && c.rounds[0].round > 1).map((c) => `${c.model.split("/")[1]} ${c.scenario}`).join(", ") || "none"}.
          Not yet implemented as scenarios: visual understanding, design critique, long context, multi-agent, creative generation, browser automation.
        </div>
      </div>
    </>
  );
}
