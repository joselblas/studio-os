import { useState } from "react";
import { api } from "../api";
import type { Bootstrap } from "../types";

interface Props {
  data: Bootstrap;
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

export function SettingsView({ data, onReload, showToast }: Props) {
  const s = data.settings;
  const [studioName, setStudioName] = useState(s.studio_name ?? "");
  const [baseUrl, setBaseUrl] = useState(s.openai_base_url ?? "");
  const [model, setModel] = useState(s.openai_model ?? "");
  const [apiKey, setApiKey] = useState(s.openai_api_key ?? "");

  const save = async (key: string, value: string, msg: string) => {
    await api.updateSetting(key, value);
    await onReload();
    showToast(msg);
  };

  const autonomy = Number(s.autonomy_level ?? "1");

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Settings</div>
          <div className="view-subtitle">Studio configuration, AI providers and data</div>
        </div>
      </div>

      <div className="settings-section">
        <h3>Studio</h3>
        <div className="setting-row">
          <div>
            <div style={{ fontWeight: 600, fontSize: 13.5 }}>Studio name</div>
            <div className="desc">Shown in the sidebar.</div>
          </div>
          <div style={{ display: "flex", gap: 8, width: 260 }}>
            <input value={studioName} onChange={(e) => setStudioName(e.target.value)} />
            <button className="btn small primary" onClick={() => save("studio_name", studioName, "Studio name saved")}>
              Save
            </button>
          </div>
        </div>

        <h3>Agent autonomy</h3>
        <div className="setting-row">
          <div>
            <div style={{ fontWeight: 600, fontSize: 13.5 }}>Default autonomy level</div>
            <div className="desc">
              L0 suggestions only · L1 assisted with approval · L2 bounded autonomous tasks · L3 coordinated
              multi-agent production. Runs from L0/L1 agents finish as suggestions awaiting your approval.
            </div>
          </div>
          <div className="segmented">
            {[0, 1, 2, 3].map((lvl) => (
              <button
                key={lvl}
                className={autonomy === lvl ? "active" : ""}
                onClick={() => save("autonomy_level", String(lvl), `Autonomy level set to L${lvl}`)}
              >
                L{lvl}
              </button>
            ))}
          </div>
        </div>

        <h3>AI provider</h3>
        <div className="setting-row">
          <div>
            <div style={{ fontWeight: 600, fontSize: 13.5 }}>Provider mode</div>
            <div className="desc">
              Simulation runs the built-in mock provider (clearly labelled, no network). Live uses an
              OpenAI-compatible endpoint. Only switch to live once an API key is configured below.
            </div>
          </div>
          <div className="segmented">
            <button
              className={s.provider_mode !== "live" ? "active" : ""}
              onClick={() => save("provider_mode", "simulation", "Provider mode: simulation")}
            >
              Simulation
            </button>
            <button
              className={s.provider_mode === "live" ? "active" : ""}
              onClick={() => {
                if (!apiKey.trim()) {
                  showToast("Add an API key first, then switch to live", true);
                  return;
                }
                save("provider_mode", "live", "Provider mode: live");
              }}
            >
              Live
            </button>
          </div>
        </div>

        <div className="setting-row" style={{ flexDirection: "column", alignItems: "stretch", gap: 10 }}>
          <div style={{ fontWeight: 600, fontSize: 13.5 }}>OpenAI-compatible endpoint</div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <div className="field" style={{ margin: 0 }}>
              <label>Base URL</label>
              <input value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} placeholder="https://api.openai.com/v1" />
            </div>
            <div className="field" style={{ margin: 0 }}>
              <label>Model</label>
              <input value={model} onChange={(e) => setModel(e.target.value)} placeholder="gpt-4o-mini" />
            </div>
          </div>
          <div className="field" style={{ margin: 0 }}>
            <label>API key (stored locally, in plaintext, on this machine only)</label>
            <input type="password" value={apiKey} onChange={(e) => setApiKey(e.target.value)} placeholder="sk-…" />
          </div>
          <div>
            <button
              className="btn primary small"
              onClick={() =>
                save("openai_api_key", apiKey, "Provider settings saved").then(() =>
                  save("openai_base_url", baseUrl, "").catch(() => {})
                )
              }
            >
              Save endpoint settings
            </button>
          </div>
        </div>

        <h3>Data</h3>
        <div className="setting-row">
          <div>
            <div style={{ fontWeight: 600, fontSize: 13.5 }}>Sample data</div>
            <div className="desc">
              The studio opens with sample projects, clients and runs so it is never an empty shell. Sample rows
              are marked with a "sample" badge everywhere.
            </div>
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            <button
              className="btn small"
              onClick={async () => {
                if (confirm("Reset all data back to the sample set? Your own projects, tasks and clients will be deleted.")) {
                  await api.resetSampleData();
                  await onReload();
                  showToast("Sample data restored");
                }
              }}
            >
              Reset to samples
            </button>
            <button
              className="btn small danger"
              onClick={async () => {
                if (confirm("Delete all sample data? Your own data is kept.")) {
                  await api.clearSampleData();
                  await onReload();
                  showToast("Sample data cleared");
                }
              }}
            >
              Clear samples
            </button>
          </div>
        </div>

        <div className="setting-row">
          <div>
            <div style={{ fontWeight: 600, fontSize: 13.5 }}>Storage</div>
            <div className="desc">
              Everything lives in a local SQLite file at ~/Library/Application Support/studio-os/studio-os.db.
              No cloud, no accounts, no telemetry.
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}