import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "../../api";

const CLAIM_LABEL: Record<string, string> = { confirmed: "Confirmed", pending: "Pending confirmation", unverified: "Not verified", not_applicable: "Not applicable" };
const PUB_LABEL: Record<string, string> = {
  not_ready: "not approved", approved: "approved: upload it yourself", approval_stale: "approval outdated (caption or file changed)",
  upload_confirmed: "uploaded (you confirmed)", scheduled: "scheduled (you confirmed)", processing: "Meta is processing it", verified: "verified in Scheduled content",
};

type Media = { path: string; thumb: string | null; duration: number; width: number; height: number; fps: number; size: number };

function useThumb(path: string | null) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    if (!path) { setSrc(null); return; }
    api.campaignImage(path).then((b) => setSrc(`data:image/jpeg;base64,${b}`)).catch(() => setSrc(null));
  }, [path]);
  return src;
}

function Player({ pieceId, path, label }: { pieceId: string; path: string; label: string }) {
  const [media, setMedia] = useState<Media | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { setMedia(null); setErr(null); api.campaignPieceMedia(pieceId, path).then(setMedia).catch((e) => setErr(String(e))); }, [pieceId, path]);
  if (err) return <div className="cmp-note">{label}: {err}</div>;
  if (!media) return <div className="cmp-note">Loading {label}…</div>;
  return (
    <figure className="cmp-player">
      <video controls preload="metadata" src={convertFileSrc(media.path)} poster={undefined} />
      <figcaption>{label} · {media.width}x{media.height} · {media.duration.toFixed(1)} s · {media.fps.toFixed(0)} fps</figcaption>
    </figure>
  );
}

export function PieceCard({ piece: p, busy, act, tz, showToast }: { piece: any; busy: boolean; act: (fn: () => Promise<any>, ok?: string) => Promise<any>; tz: string; showToast: (m: string, err?: boolean) => void }) {
  const [media, setMedia] = useState<Media | null>(null);
  const [open, setOpen] = useState(false);
  const [play, setPlay] = useState(false);
  const [compare, setCompare] = useState(false);
  const [guide, setGuide] = useState<{ platform: string; steps: string[] } | null>(null);
  const exportPath: string | null = p.export_path ?? null;
  useEffect(() => {
    setMedia(null);
    if (exportPath) api.campaignPieceMedia(p.id).then(setMedia).catch(() => setMedia(null));
  }, [p.id, exportPath, p.spec_version]);
  const thumb = useThumb(media?.thumb ?? null);

  const versions: { label: string; path: string }[] = [];
  if (exportPath) versions.push({ label: "Current", path: exportPath });
  (p.spec_history ?? []).slice().reverse().forEach((h: any, i: number) => { if (h.export_path) versions.push({ label: `Earlier export ${i + 1}`, path: h.export_path }); });
  const [a, setA] = useState(0);
  const [b, setB] = useState(1);

  const qa = p.qa?.checks ? (p.qa.failed > 0 ? "QA failed" : "QA passed, review pending") : exportPath ? "no QA yet" : "no export yet";
  const waiting = p.unresolved?.length ?? 0;
  const anyApproved = ["instagram", "facebook"].some((pl) => p.publication_state?.[pl] === "approved");
  const state = anyApproved ? "approved, to upload" : qa;

  return (
    <article className="cmp-piece" data-state={p.qa?.failed > 0 ? "failed" : waiting > 0 ? "waiting" : "ok"}>
      <div className="cmp-piece-top">
        <div className="cmp-thumb">
          {thumb ? <img src={thumb} alt={`Frame of piece ${p.position}`} /> : <span>{exportPath ? "no thumbnail" : "no export"}</span>}
        </div>
        <div className="cmp-piece-main">
          <h4>{p.position}. {p.title}</h4>
          <div className="cmp-meta">
            {media ? `${media.width}x${media.height} · ${media.duration.toFixed(1)} s · ` : ""}spec v{p.spec_version} · {state}
          </div>
          {p.concept ? <p className="cmp-concept">{p.concept}</p> : null}
          <div className="cmp-chips">
            <span className="cmp-chip" data-tone={waiting ? "warn" : "ok"}>{waiting ? `${waiting} to confirm` : "facts resolved"}</span>
            {["instagram", "facebook"].map((pl) => <span key={pl} className="cmp-chip" data-tone={p.publication_state?.[pl] === "verified" ? "ok" : p.publication_state?.[pl] === "approval_stale" ? "bad" : "idle"}>{pl}: {PUB_LABEL[p.publication_state?.[pl]] ?? p.publication_state?.[pl]}</span>)}
          </div>
          <div className="cmp-actions">
            {exportPath && <button className="btn small" onClick={() => setPlay((v) => !v)}>{play ? "Close player" : "Play"}</button>}
            {versions.length > 1 && <button className="btn small" onClick={() => setCompare((v) => !v)}>{compare ? "Close comparison" : "Compare versions"}</button>}
            {exportPath && <button className="btn small" onClick={() => revealItemInDir(exportPath).catch((e) => showToast(String(e), true))}>Show file</button>}
            <button className="btn small" onClick={() => setOpen((v) => !v)}>{open ? "Hide details" : "Captions, facts and publication"}</button>
          </div>
        </div>
      </div>
      {play && exportPath && <Player pieceId={p.id} path={exportPath} label="Current export" />}
      {compare && versions.length > 1 && (
        <div className="cmp-compare">
          <div className="cmp-compare-pick">
            <select value={a} onChange={(e) => setA(+e.target.value)}>{versions.map((v, i) => <option key={i} value={i}>{v.label}</option>)}</select>
            <select value={b} onChange={(e) => setB(+e.target.value)}>{versions.map((v, i) => <option key={i} value={i}>{v.label}</option>)}</select>
          </div>
          <div className="cmp-compare-grid">
            <Player pieceId={p.id} path={versions[a].path} label={versions[a].label} />
            <Player pieceId={p.id} path={versions[b].path} label={versions[b].label} />
          </div>
        </div>
      )}
      {open && (
        <div className="cmp-piece-body">
          {p.qa?.checks && (
            <details>
              <summary>Technical QA: {p.qa.machine_verdict}</summary>
              <table className="res-table"><tbody>
                {p.qa.checks.map((k: any) => <tr key={k.name}><td>{k.name}</td><td>{k.ok === true ? "pass" : k.ok === false ? "FAIL" : "needs a person"}</td><td>{k.detail}</td></tr>)}
              </tbody></table>
            </details>
          )}
          <h5>Fact registry</h5>
          <table className="res-table"><tbody>
            {(p.claims ?? []).map((k: any) => (
              <tr key={k.id}>
                <td>{k.text}<div className="cmp-sub">{k.source}{k.context ? `: ${k.context}` : ""}</div></td>
                <td>
                  <select value={k.status} onChange={(e) => act(() => api.campaignClaimSet(p.id, k.id, e.target.value))}>
                    {Object.entries(CLAIM_LABEL).map(([v, l]) => <option key={v} value={v}>{l}</option>)}
                  </select>
                </td>
              </tr>
            ))}
          </tbody></table>
          {["instagram", "facebook"].map((pl) => (
            <div key={pl} className="cmp-pub">
              <strong>{pl}</strong>: {PUB_LABEL[p.publication_state?.[pl]] ?? p.publication_state?.[pl]}
              <textarea className="input" rows={3} defaultValue={p.copy?.[pl] ?? ""} onBlur={(e) => { if (e.target.value !== (p.copy?.[pl] ?? "")) void act(() => api.campaignPieceUpdate(p.id, { copy: { [pl]: e.target.value } })); }} />
              {(p.publication_blockers?.[pl] ?? []).length > 0 && <div className="cmp-sub">Before approving: {p.publication_blockers[pl].join(" | ")}</div>}
              <div className="cmp-actions">
                {p.publication_state?.[pl] !== "approved" && <button className="btn small" disabled={busy} onClick={() => act(() => api.campaignPublication(p.id, pl, "approve"), "Approved for this publication only")}>Approve this publication</button>}
                <button className="btn small" onClick={async () => setGuide({ platform: pl, steps: await api.campaignGuide(p.id, pl) })}>Meta guide</button>
                {p.publication_state?.[pl] === "approved" && <button className="btn small" onClick={() => act(() => api.campaignPublication(p.id, pl, "confirm_upload"))}>I uploaded it</button>}
                {p.publication_state?.[pl] === "upload_confirmed" && <button className="btn small" disabled={!tz.trim()} title="Write the time zone Meta shows in the field above first" onClick={() => void act(() => api.campaignPublication(p.id, pl, "confirm_scheduled", { date: p.copy?.date, time: p.copy?.time, timezone: tz.trim() }))}>I scheduled it</button>}
                {["scheduled", "processing"].includes(p.publication_state?.[pl]) && (
                  <>
                    <button className="btn small" onClick={() => act(() => api.campaignPublication(p.id, pl, "report_processing"))}>Meta says Processing</button>
                    <button className="btn small" onClick={() => act(() => api.campaignPublication(p.id, pl, "confirm_verified", { checks: { video: true, caption: true, account: true, date: true, time: true, timezone: true } }), "Verified")}>I checked video, caption, account, date, time and time zone in Scheduled</button>
                  </>
                )}
              </div>
              {guide && guide.platform === pl && <ol>{guide.steps.map((s, i) => <li key={i}>{s}</li>)}</ol>}
            </div>
          ))}
        </div>
      )}
    </article>
  );
}
