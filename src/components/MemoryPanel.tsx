import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";

type Status = {
  engine: { installed: boolean; path: string | null };
  model: { name: string; label: string; present: boolean; size_bytes: number | null; sha256_ok: boolean | null };
  semantic: { working: boolean; reason?: string };
  scopes: { scope: string; docs: number; index_bytes: number; sync_ms: number; semantic: boolean }[];
  documents_approved: number;
  pending_changes: number;
  last_sync: string | null;
  last_sync_ms: number | null;
  search_health: { ok: boolean | null; ms?: number; query?: string; error?: string | null };
  errors: string[];
  syncing: boolean;
  index_bytes: number;
};

const mb = (n: number | null | undefined) => (n == null ? "unknown" : `${(n / 1048576).toFixed(1)} MB`);

export function MemoryPanel({ showToast }: { showToast?: (m: string) => void }) {
  const [s, setS] = useState<Status | null>(null);
  const load = () => api.memoryStatus().then(setS).catch(() => setS(null));
  useEffect(() => {
    void load();
    const t = setInterval(load, 10000);
    const un = [listen("memory://status", load)];
    return () => { clearInterval(t); un.forEach((u) => u.then((f) => f())); };
  }, []);
  if (!s) return <div className="empty">Checking the memory engine…</div>;
  const state = !s.engine.installed ? "not installed" : s.syncing ? "syncing" : s.semantic.working ? "ready: keyword and semantic" : s.search_health.ok ? "keyword only" : "needs attention";
  return (
    <div className="mem-panel">
      <h3 className="res-h">Shared memory</h3>
      <table className="res-table">
        <tbody>
          <tr><td>Engine</td><td><strong>{state}</strong>{s.engine.path ? <span className="mono"> {s.engine.path}</span> : null}</td></tr>
          <tr><td>Model</td><td>{s.model.label} ({s.model.name}), {mb(s.model.size_bytes)}, SHA-256 {s.model.sha256_ok == null ? "not checked" : s.model.sha256_ok ? "matches the pinned value" : "DOES NOT MATCH"}</td></tr>
          <tr><td>Semantic search</td><td>{s.semantic.working ? "working (a real search found a known document)" : `not working: ${s.semantic.reason || "not verified yet"}`}</td></tr>
          <tr><td>Indexed roots</td><td>{s.scopes.length === 0 ? "none yet" : s.scopes.map((x) => `${x.scope}: ${x.docs} doc(s), ${mb(x.index_bytes)}`).join("; ")}</td></tr>
          <tr><td>Approved documents</td><td>{s.documents_approved} (only approved knowledge is indexed; pending and rejected items are not)</td></tr>
          <tr><td>Last successful sync</td><td className="mono">{s.last_sync ? `${s.last_sync} (${s.last_sync_ms} ms)` : "not yet"}</td></tr>
          <tr><td>Pending changes</td><td>{s.pending_changes}</td></tr>
          <tr><td>Search health</td><td>{s.search_health.ok == null ? "not checked yet" : s.search_health.ok ? `ok, ${s.search_health.ms} ms` : `failed ${s.search_health.error ?? ""}`}</td></tr>
          <tr><td>Index size</td><td>{mb(s.index_bytes)}</td></tr>
          <tr><td>Errors</td><td>{s.errors.length === 0 ? "none" : s.errors.join(" | ")}</td></tr>
        </tbody>
      </table>
      <div className="office-actions">
        <button className="btn small" onClick={() => api.memorySync().then(() => showToast?.("Memory refresh started"))}>Refresh memory now</button>
        <span className="muted"> The index is derived from approved knowledge and can be rebuilt at any time.</span>
      </div>
    </div>
  );
}
