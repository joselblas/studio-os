import { useCallback, useEffect, useState } from "react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "../api";
import type { Bootstrap } from "../types";

/* eslint-disable @typescript-eslint/no-explicit-any */
interface Props {
  data: Bootstrap;
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

const TABS = [
  ["general", "General"],
  ["providers", "AI Providers & Models"],
  ["agents", "Agents & Automation"],
  ["usage", "Usage & Consumption"],
  ["workspace", "Workspace & Data"],
  ["about", "About"],
] as const;
type TabId = (typeof TABS)[number][0];

const fmtMs = (n?: number | null) => (n == null ? "unavailable" : n >= 60000 ? `${(n / 60000).toFixed(1)} min` : `${(n / 1000).toFixed(1)} s`);
const fmtNum = (n?: number | null) => (n == null ? "unavailable" : Math.round(n).toLocaleString());
const fmtCost = (n?: number | null) => (n == null ? "unavailable" : `$${n.toFixed(4)}`);
const fmtBytes = (n?: number | null) => (n == null ? "unavailable" : n > 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${(n / 1024).toFixed(0)} KB`);

function Row({ title, desc, children }: { title: string; desc?: React.ReactNode; children?: React.ReactNode }) {
  return (
    <div className="setting-row">
      <div>
        <div style={{ fontWeight: 600, fontSize: 13.5 }}>{title}</div>
        {desc && <div className="desc">{desc}</div>}
      </div>
      {children}
    </div>
  );
}

function Source({ s }: { s: string }) {
  const kind = s.startsWith("measured") ? "Measured" : s.startsWith("provider") ? "Provider-reported" : s.startsWith("estimated") ? "Estimated" : s.startsWith("unavailable") ? "Unavailable" : s;
  return <span className="lab-note"> · {kind}</span>;
}

function useLoad<T>(fn: () => Promise<T>) {
  const [state, setState] = useState<{ data: T | null; error: string | null; loading: boolean }>({ data: null, error: null, loading: true });
  const load = useCallback(() => {
    setState((s) => ({ ...s, loading: true, error: null }));
    fn()
      .then((data) => setState({ data, error: null, loading: false }))
      .catch((e) => setState({ data: null, error: String(e), loading: false }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(load, [load]);
  return { ...state, reload: load };
}

function Status({ loading, error, onRetry }: { loading: boolean; error: string | null; onRetry: () => void }) {
  if (loading) return <div className="lab-note">Loading…</div>;
  if (error)
    return (
      <div className="lab-warn">
        Could not load: {error}{" "}
        <button className="btn small" onClick={onRetry}>
          Retry
        </button>
      </div>
    );
  return null;
}

type Save = (key: string, value: string, msg?: string) => Promise<void>;

export function SettingsView({ data, onReload, showToast }: Props) {
  const [tab, setTab] = useState<TabId>("general");
  const s = data.settings;

  const save: Save = async (key, value, msg) => {
    try {
      await api.updateSetting(key, value);
      await onReload();
      if (msg) showToast(msg);
    } catch (e) {
      showToast(`Could not save: ${e}`, true);
    }
  };

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Settings</div>
          <div className="view-subtitle">Studio configuration, providers, agents, usage and data</div>
        </div>
      </div>

      <div className="lab-tabs settings-tabs" role="tablist">
        {TABS.map(([id, label]) => (
          <button key={id} role="tab" aria-selected={tab === id} className={`lab-tab ${tab === id ? "active" : ""}`} onClick={() => setTab(id)}>
            {label}
          </button>
        ))}
      </div>

      <div className="settings-section">
        {tab === "general" && <General s={s} save={save} />}
        {tab === "providers" && <Providers s={s} save={save} showToast={showToast} />}
        {tab === "agents" && <AgentsTab data={data} s={s} save={save} onReload={onReload} showToast={showToast} />}
        {tab === "usage" && <UsageTab />}
        {tab === "workspace" && <Workspace onReload={onReload} showToast={showToast} save={save} />}
        {tab === "about" && <About showToast={showToast} />}
      </div>
    </div>
  );
}

function General({ s, save }: { s: Record<string, string>; save: Save }) {
  const [name, setName] = useState(s.studio_name ?? "");
  const auto = s.auto_update_check !== "0";
  return (
    <>
      <h3>Studio</h3>
      <Row title="Studio name" desc="Shown in the sidebar.">
        <div style={{ display: "flex", gap: 8, width: 260 }}>
          <input aria-label="Studio name" value={name} onChange={(e) => setName(e.target.value)} />
          <button className="btn small primary" onClick={() => save("studio_name", name.trim() || "My Studio", "Studio name saved")}>
            Save
          </button>
        </div>
      </Row>
      <h3>Updates</h3>
      <Row title="Check for updates on launch" desc="Looks for a new signed release when the app starts. It only notifies; nothing is installed without you. Manual check and install are in About.">
        <div className="segmented">
          <button className={auto ? "active" : ""} onClick={() => save("auto_update_check", "1", "Update check on launch: on")}>
            On
          </button>
          <button className={!auto ? "active" : ""} onClick={() => save("auto_update_check", "0", "Update check on launch: off")}>
            Off
          </button>
        </div>
      </Row>
    </>
  );
}

function Providers({ s, save, showToast }: { s: Record<string, string>; save: Save; showToast: (m: string, e?: boolean) => void }) {
  const [baseUrl, setBaseUrl] = useState(s.openai_base_url ?? "");
  const [model, setModel] = useState(s.openai_model ?? "");
  const [apiKey, setApiKey] = useState("");
  const keySet = s.openai_api_key_set === "1";
  const [rayito, setRayito] = useState(s.lab_rayito_url ?? "");
  const [busy, setBusy] = useState<string | null>(null);
  const lab = useLoad(() => api.labOverview());

  const run = async (id: string, fn: () => Promise<any>, ok: string) => {
    setBusy(id);
    try {
      await fn();
      lab.reload();
      showToast(ok);
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setBusy(null);
    }
  };

  const models: any[] = lab.data?.models ?? [];
  const live = s.provider_mode === "live";
  return (
    <>
      <h3>Agent provider</h3>
      <Row title="Provider mode" desc="Dry run uses the built-in mock provider: no model is called, no tokens or cost are recorded, output is labelled. Live uses the OpenAI-compatible endpoint below and needs an API key.">
        <div className="segmented">
          <button className={!live ? "active" : ""} onClick={() => save("provider_mode", "simulation", "Provider mode: simulation")}>
            Dry run
          </button>
          <button
            className={live ? "active" : ""}
            onClick={() => {
              if (!keySet) return showToast("Save an API key first, then switch to live", true);
              save("provider_mode", "live", "Provider mode: live");
            }}
          >
            Live
          </button>
        </div>
      </Row>
      <div className="setting-row" style={{ flexDirection: "column", alignItems: "stretch", gap: 10 }}>
        <div style={{ fontWeight: 600, fontSize: 13.5 }}>OpenAI-compatible endpoint</div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
          <div className="field" style={{ margin: 0 }}>
            <label htmlFor="set-base">Base URL</label>
            <input id="set-base" value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} placeholder="https://api.openai.com/v1" />
          </div>
          <div className="field" style={{ margin: 0 }}>
            <label htmlFor="set-model">Model</label>
            <input id="set-model" value={model} onChange={(e) => setModel(e.target.value)} placeholder="gpt-4o-mini" />
          </div>
        </div>
        <div className="field" style={{ margin: 0 }}>
          <label htmlFor="set-key">API key (stored in the macOS Keychain, write-only: it is never shown again) <b>{keySet ? "set" : "not set"}</b></label>
          <input id="set-key" type="password" value={apiKey} onChange={(e) => setApiKey(e.target.value)} placeholder={keySet ? "Enter a new key to replace the stored one" : "sk-..."} autoComplete="off" />
        </div>
        <div>
          <button
            className="btn primary small"
            onClick={async () => {
              await save("openai_base_url", baseUrl);
              if (apiKey.trim()) {
                await api.setSecret("openai_api_key", apiKey);
                setApiKey("");
              }
              await save("openai_model", model, "Endpoint settings saved");
            }}
          >
            Save endpoint settings
          </button>
        </div>
      </div>

      <h3>Local model server (Rayito, Ollama)</h3>
      <Row title="Ollama endpoint" desc="Used by the AI Lab for local inference. Nothing is downloaded automatically.">
        <div style={{ display: "flex", gap: 8, width: 320 }}>
          <input aria-label="Ollama endpoint" value={rayito} onChange={(e) => setRayito(e.target.value)} placeholder="http://192.168.1.150:11434" />
          <button className="btn small primary" onClick={() => save("lab_rayito_url", rayito.trim(), "Ollama endpoint saved")}>
            Save
          </button>
        </div>
      </Row>

      <h3>Discovered models</h3>
      <div style={{ display: "flex", gap: 8, marginBottom: 10 }}>
        <button className="btn small" disabled={busy !== null} onClick={() => run("disc", () => api.labDiscover(), "Discovery finished")}>
          {busy === "disc" ? "Discovering…" : "Discover models"}
        </button>
        <button className="btn small" disabled={busy !== null} onClick={() => run("ray", () => api.labCheckRayito(), "Rayito checked")}>
          {busy === "ray" ? "Testing Rayito…" : "Test Rayito connection"}
        </button>
      </div>
      <Status loading={lab.loading} error={lab.error} onRetry={lab.reload} />
      {!lab.loading && !lab.error && models.length === 0 && <div className="lab-note">No models discovered yet. Run discovery.</div>}
      {models.length > 0 && (
        <table className="lab-table">
          <thead>
            <tr>
              <th>Model</th>
              <th>Where</th>
              <th>Status</th>
              <th>Cost</th>
            </tr>
          </thead>
          <tbody>
            {models.map((m) => (
              <tr key={m.id}>
                <td>
                  {m.display_name || m.id}
                  <div className="lab-note">{m.id}</div>
                </td>
                <td>{m.locality}</td>
                <td>
                  {m.availability}
                  {m.blocked_reason ? <div className="lab-note">{m.blocked_reason}</div> : null}
                </td>
                <td>{m.locality === "local" ? "local" : m.free ? "free tier" : "unverified"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </>
  );
}

function AgentsTab({ data, s, save, onReload, showToast }: { data: Bootstrap; s: Record<string, string>; save: Save; onReload: () => Promise<void>; showToast: (m: string, e?: boolean) => void }) {
  const autonomy = Number(s.autonomy_level ?? "1");
  const lab = useLoad(() => api.labOverview());
  return (
    <>
      <h3>Autonomy</h3>
      <Row title="Default autonomy level" desc="L0 suggestions only, L1 assisted with approval, L2 bounded autonomous tasks, L3 coordinated multi-agent production. Runs from L0/L1 agents finish as suggestions awaiting your approval.">
        <div className="segmented">
          {[0, 1, 2, 3].map((lvl) => (
            <button key={lvl} className={autonomy === lvl ? "active" : ""} onClick={() => save("autonomy_level", String(lvl), `Default autonomy set to L${lvl}`)}>
              L{lvl}
            </button>
          ))}
        </div>
      </Row>

      <h3>Agents ({data.agents.length})</h3>
      {data.agents.length === 0 && <div className="lab-note">No agents configured.</div>}
      {data.agents.map((a) => (
        <Row key={a.id} title={`${a.name} · ${a.role}`} desc={`${a.department} · ${a.provider}/${a.model} · ${a.status}`}>
          <div className="segmented" aria-label={`Autonomy for ${a.name}`}>
            {[0, 1, 2, 3].map((lvl) => (
              <button
                key={lvl}
                className={a.autonomy_level === lvl ? "active" : ""}
                onClick={async () => {
                  try {
                    await api.setAgentAutonomy(a.id, lvl);
                    await onReload();
                    showToast(`${a.name}: L${lvl}`);
                  } catch (e) {
                    showToast(String(e), true);
                  }
                }}
              >
                L{lvl}
              </button>
            ))}
          </div>
        </Row>
      ))}

      <h3>Automation limits</h3>
      <Status loading={lab.loading} error={lab.error} onRetry={lab.reload} />
      {lab.data && (
        <>
          <Row title="Benchmark queue" desc="Benchmarks run one at a time. A model is never swapped silently and paid models are never run without explicit permission." />
          <Row title="Remote benchmark runs per app session">
            <span>
              {lab.data.counts.session_remote_runs} / {lab.data.usage.session_remote_cap}
            </span>
          </Row>
          <Row title="Daily provider quota" desc={lab.data.usage.daily_limit} />
        </>
      )}
    </>
  );
}

function UsageTab() {
  const u = useLoad(() => api.usageSummary());
  const d = u.data;
  return (
    <>
      <Status loading={u.loading} error={u.error} onRetry={u.reload} />
      {d && (
        <>
          <h3>Agent runs</h3>
          {d.agent_runs.runs === 0 ? (
            <div className="lab-note">No agent runs yet. Run an agent from the Agents or Tasks view and its usage will appear here.</div>
          ) : (
            <>
              <Row title="Runs">
                <span>
                  {d.agent_runs.runs} ({d.agent_runs.simulated_runs} simulated)
                </span>
              </Row>
              <Row title="Tokens in / out">
                <span>
                  {fmtNum(d.agent_runs.tokens_in)} / {fmtNum(d.agent_runs.tokens_out)}
                  <Source s={d.agent_runs.token_source} />
                </span>
              </Row>
              <Row title="Cost">
                <span>
                  {fmtCost(d.agent_runs.cost)}
                  <Source s={d.agent_runs.cost_source} />
                </span>
              </Row>
            </>
          )}
          <h3>AI Lab benchmarks</h3>
          {d.lab_runs.runs === 0 ? (
            <div className="lab-note">No benchmark runs yet.</div>
          ) : (
            <>
              <Row title="Runs">
                <span>{d.lab_runs.runs}</span>
              </Row>
              <Row title="Total runtime">
                <span>
                  {fmtMs(d.lab_runs.runtime_ms)}
                  <Source s={d.lab_runs.runtime_source} />
                </span>
              </Row>
              <Row title="Tokens in / out">
                <span>
                  {fmtNum(d.lab_runs.tokens_in)} / {fmtNum(d.lab_runs.tokens_out)}
                  <Source s={d.lab_runs.token_source} />
                </span>
              </Row>
              <Row title="Cost">
                <span>
                  {fmtCost(d.lab_runs.cost)}
                  <Source s={d.lab_runs.cost_source} />
                </span>
              </Row>
              <table className="lab-table" style={{ marginTop: 10 }}>
                <thead>
                  <tr>
                    <th>Provider</th>
                    <th>Runs</th>
                    <th>Runtime</th>
                    <th>Tokens in</th>
                    <th>Tokens out</th>
                    <th>Cost</th>
                  </tr>
                </thead>
                <tbody>
                  {d.by_provider.map((p: any) => (
                    <tr key={p.provider}>
                      <td>{p.provider}</td>
                      <td>{p.runs}</td>
                      <td>{fmtMs(p.runtime_ms)}</td>
                      <td>{fmtNum(p.tokens_in)}</td>
                      <td>{fmtNum(p.tokens_out)}</td>
                      <td>{fmtCost(p.cost)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}
        </>
      )}
    </>
  );
}

function Workspace({ onReload, showToast, save }: { onReload: () => Promise<void>; showToast: (m: string, e?: boolean) => void; save: Save }) {
  const w = useLoad(() => api.workspaceInfo());
  const d = w.data;
  return (
    <>
      <Status loading={w.loading} error={w.error} onRetry={w.reload} />
      {d && (
        <>
          <h3>Storage</h3>
          <Row title="Data folder" desc={d.data_dir}>
            <button className="btn small" onClick={() => revealItemInDir(d.db_path).catch((e) => showToast(String(e), true))}>
              Show in Finder
            </button>
          </Row>
          <Row title="Database size" desc="Everything is a single local SQLite file. No cloud, no accounts, no telemetry.">
            <span>{fmtBytes(d.db_bytes)}</span>
          </Row>
          <h3>Contents</h3>
          <table className="lab-table">
            <tbody>
              {Object.entries(d.counts).map(([k, v]) => (
                <tr key={k}>
                  <td>{k.replace("_", " ")}</td>
                  <td>{String(v)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <h3>Demo content</h3>
          {d.sample_rows === 0 ? (
            <div className="lab-note">This workspace has no demo content.</div>
          ) : (
            <Row title={`${d.sample_rows} demo rows from an earlier version`} desc="Hidden by default. Real projects, runs and benchmark history are never touched by these controls.">
              <div style={{ display: "flex", gap: 8 }}>
                <button
                  className="btn small"
                  onClick={async () => {
                    await save("show_sample_data", d.show_sample_data ? "0" : "1");
                    w.reload();
                  }}
                >
                  {d.show_sample_data ? "Hide" : "Show"}
                </button>
                <button
                  className="btn small danger"
                  onClick={async () => {
                    if (!confirm("Delete the demo rows? Only rows marked as demo content are removed.")) return;
                    try {
                      await api.clearSampleData();
                      await onReload();
                      w.reload();
                      showToast("Demo content removed");
                    } catch (e) {
                      showToast(String(e), true);
                    }
                  }}
                >
                  Delete demo content
                </button>
              </div>
            </Row>
          )}
        </>
      )}
    </>
  );
}

type UpdState =
  | { k: "idle" }
  | { k: "checking" }
  | { k: "uptodate" }
  | { k: "available"; update: Update }
  | { k: "downloading"; done: number; total: number | null }
  | { k: "ready" }
  | { k: "error"; msg: string };

function describeUpdaterError(e: unknown): string {
  const m = String(e);
  if (/signature/i.test(m)) return `Update rejected: its signature could not be verified. Nothing was installed. (${m})`;
  if (/fetch|network|request|connect|dns|status code|404|release json/i.test(m)) return `Could not reach the update server, or no release is published yet. (${m})`;
  return m;
}

function About({ showToast }: { showToast: (m: string, e?: boolean) => void }) {
  const info = useLoad(() => api.appInfo());
  const [st, setSt] = useState<UpdState>({ k: "idle" });
  const i = info.data;

  const doCheck = async () => {
    setSt({ k: "checking" });
    try {
      const u = await check();
      setSt(u ? { k: "available", update: u } : { k: "uptodate" });
    } catch (e) {
      setSt({ k: "error", msg: describeUpdaterError(e) });
    }
  };

  const install = async (u: Update) => {
    let total: number | null = null;
    let done = 0;
    setSt({ k: "downloading", done: 0, total: null });
    try {
      await u.downloadAndInstall((ev) => {
        if (ev.event === "Started") total = ev.data.contentLength ?? null;
        if (ev.event === "Progress") done += ev.data.chunkLength;
        setSt({ k: "downloading", done, total });
      });
      setSt({ k: "ready" });
    } catch (e) {
      setSt({ k: "error", msg: describeUpdaterError(e) });
      showToast("Update failed", true);
    }
  };

  return (
    <>
      <Status loading={info.loading} error={info.error} onRetry={info.reload} />
      {i && (
        <>
          <h3>Studio OS</h3>
          <Row title="Version">
            <span>{i.version}</span>
          </Row>
          <Row title="Commit">
            <span>{i.commit ?? "unavailable"}</span>
          </Row>
          <Row title="Built">
            <span>
              {i.build_date || "unavailable"} · {i.profile}
            </span>
          </Row>
          <Row title="Runtime">
            <span>
              Tauri {i.tauri} · {i.os} {i.arch}
            </span>
          </Row>
          <Row title="Data folder">
            <span className="lab-note">{i.data_dir}</span>
          </Row>
        </>
      )}
      <h3>Software update</h3>
      <div className="setting-row" style={{ flexDirection: "column", alignItems: "stretch", gap: 10 }}>
        {st.k === "idle" && <div className="lab-note">Updates are downloaded from GitHub Releases and verified against the signing key built into this app before installation.</div>}
        {st.k === "checking" && <div className="lab-note">Checking for updates…</div>}
        {st.k === "uptodate" && <div className="lab-note">You are on the latest version ({i?.version}).</div>}
        {st.k === "available" && (
          <div>
            <b>Version {st.update.version} is available.</b>
            {st.update.body && <div className="lab-pre">{st.update.body}</div>}
          </div>
        )}
        {st.k === "downloading" && (
          <div>
            <div className="lab-note">Downloading… {st.total ? `${Math.min(100, Math.round((st.done / st.total) * 100))}%` : fmtBytes(st.done)}</div>
            <div className="lab-bar">
              <div style={{ width: st.total ? `${Math.min(100, (st.done / st.total) * 100)}%` : "30%", background: "var(--accent)" }} />
            </div>
          </div>
        )}
        {st.k === "ready" && <div className="lab-note">Update installed. Restart Studio OS to use it.</div>}
        {st.k === "error" && (
          <div className="lab-warn" role="alert">
            {st.msg}
          </div>
        )}
        <div style={{ display: "flex", gap: 8 }}>
          {(st.k === "idle" || st.k === "uptodate" || st.k === "error") && (
            <button className="btn small" onClick={doCheck}>
              Check for updates
            </button>
          )}
          {st.k === "available" && (
            <button className="btn primary small" onClick={() => install(st.update)}>
              Download and install
            </button>
          )}
          {st.k === "ready" && (
            <button className="btn primary small" onClick={() => relaunch()}>
              Restart now
            </button>
          )}
        </div>
      </div>
    </>
  );
}
