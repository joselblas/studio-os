import { useCallback, useEffect, useState } from "react";
import { api } from "../api";

/* eslint-disable @typescript-eslint/no-explicit-any */

const CATEGORIES = ["instruction", "decision", "technical", "design", "client", "workflow", "deliverable", "history", "proposal", "asset", "general"];
const CONFIDENCES = ["high", "medium", "low", "unrated"];
type Status = "pending" | "approved" | "rejected";

// Imported knowledge stays out of every chat until a person approves it here.
export function KnowledgeReview({ projectId, folder, showToast }: { projectId: string; folder: string | null; showToast: (m: string, e?: boolean) => void }) {
  const [d, setD] = useState<any>(null);
  const [status, setStatus] = useState<Status>("pending");
  const [open, setOpen] = useState<string | null>(null);
  const [full, setFull] = useState<string>("");
  const [busy, setBusy] = useState(false);
  const [confirmAll, setConfirmAll] = useState(false);
  const [edit, setEdit] = useState<Record<string, { category?: string; confidence?: string }>>({});

  const load = useCallback(() => {
    api.knowledgeList(projectId).then(setD).catch((e) => showToast(String(e), true));
  }, [projectId, showToast]);
  useEffect(load, [load]);

  const review = async (ids: string[], to: Status) => {
    // Corrections made in the row apply only to that row.
    for (const id of ids) {
      const e = edit[id] ?? {};
      await api.knowledgeReview([id], to, e.category ?? null, e.confidence ?? null).catch((x) => showToast(String(x), true));
    }
    load();
  };

  const [exportPath, setExportPath] = useState("");
  const importExport = async () => {
    setBusy(true);
    try {
      const s = await api.knowledgeImportExport(projectId, exportPath);
      showToast(`Imported ${s.conversations} ${s.format} conversations: ${s.added} new, ${s.changed} changed, ${s.unchanged} unchanged. All are pending review.`);
      setExportPath("");
      load();
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setBusy(false);
    }
  };

  const rescan = async () => {
    setBusy(true);
    try {
      const s = await api.scanProject(projectId);
      showToast(`Rescanned: ${s.added} new, ${s.changed} changed, ${s.unchanged} unchanged. Nothing was changed in the folder.`);
      load();
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setBusy(false);
    }
  };

  const toggle = async (id: string) => {
    if (open === id) return setOpen(null);
    setOpen(id);
    setFull(await api.knowledgeItem(id).catch(() => ""));
  };

  if (!d) return <div className="intel-loading">Loading knowledge...</div>;
  const items: any[] = d.items.filter((i: any) => i.review_status === status);

  return (
    <div className="view">
      <div className="intel-bar">
        <div className="readonly-note">Read-only import{folder ? `: ${folder}` : ""}. Studio OS never writes to the source. Approved items are used by chat; pending and rejected items are not.</div>
        <button className="btn small" disabled={busy} onClick={rescan}>{busy ? "Scanning..." : "Rescan"}</button>
      </div>

      <div className="kn-import">
        <input value={exportPath} onChange={(e) => setExportPath(e.target.value)} placeholder="Path to a ChatGPT or Claude export (conversations.json or the .zip)" />
        <button className="btn small" disabled={busy || !exportPath.trim()} onClick={importExport}>Import export</button>
      </div>

      <div className="segmented" style={{ marginBottom: 12 }}>
        {(["pending", "approved", "rejected"] as Status[]).map((s) => (
          <button key={s} className={status === s ? "active" : ""} onClick={() => setStatus(s)}>
            {s} ({d[s]})
          </button>
        ))}
      </div>

      {status === "pending" && items.length > 0 && (
        <p className="muted" style={{ marginBottom: 10 }}>
          Confidence reflects how the item was obtained, not whether it is correct. A document says what it says; nobody has verified it. Check each item, correct the category if needed, then approve.
        </p>
      )}

      {status === "pending" && items.length > 1 && (
        <div className="kn-bulk">
          {!confirmAll ? (
            <button className="btn small" onClick={() => setConfirmAll(true)}>Approve all {items.length} pending</button>
          ) : (
            <span className="kn-confirm">
              These {items.length} items become active context for chat. Any item can be moved back to pending later.
              <button className="btn primary small" onClick={() => { setConfirmAll(false); review(items.map((i) => i.id), "approved"); }}>Yes, approve all</button>
              <button className="btn ghost small" onClick={() => setConfirmAll(false)}>Cancel</button>
            </span>
          )}
        </div>
      )}
      <div className="kn-list">
        {items.map((i) => (
          <div key={i.id} className="kn-item">
            <div className="kn-head">
              <button className="kn-title" onClick={() => toggle(i.id)} aria-expanded={open === i.id}>{i.title}</button>
              {i.stale && <span className="tag warn">source changed or removed</span>}
            </div>
            <div className="kn-meta">
              <span>{i.source_date ? `file date ${i.source_date}` : "no date"}</span>
              <span>{i.bytes != null ? `${Math.max(1, Math.round(i.bytes / 1024))} KB` : ""}</span>
              <span title={i.source_path ?? ""}>{i.origin}</span>
            </div>
            {open === i.id ? <pre className="kn-full">{full || "(empty)"}</pre> : <div className="kn-excerpt">{i.excerpt}</div>}
            <div className="kn-actions">
              <label>Category
                <select value={edit[i.id]?.category ?? i.category} onChange={(e) => setEdit({ ...edit, [i.id]: { ...edit[i.id], category: e.target.value } })}>
                  {CATEGORIES.map((c) => <option key={c}>{c}</option>)}
                </select>
              </label>
              <label>Confidence
                <select value={edit[i.id]?.confidence ?? i.confidence} onChange={(e) => setEdit({ ...edit, [i.id]: { ...edit[i.id], confidence: e.target.value } })}>
                  {CONFIDENCES.map((c) => <option key={c}>{c}</option>)}
                </select>
              </label>
              <span style={{ flex: 1 }} />
              {status !== "approved" && <button className="btn primary small" onClick={() => review([i.id], "approved")}>Approve</button>}
              {status !== "rejected" && <button className="btn small" onClick={() => review([i.id], "rejected")}>Reject</button>}
              {status !== "pending" && <button className="btn ghost small" onClick={() => review([i.id], "pending")}>Back to pending</button>}
            </div>
          </div>
        ))}
        {items.length === 0 && <div className="muted">Nothing {status}.</div>}
      </div>
    </div>
  );
}
