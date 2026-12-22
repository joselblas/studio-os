import type { ReactElement } from "react";
import { useEffect, useState } from "react";

// The production floor. One station per phase; the character is the real agent that does that phase.
// The state of every station is derived from the phase state the backend stores. Nothing here is a timer or a guess.

export type StationState = "idle" | "working" | "reviewing" | "waiting" | "blocked" | "failed" | "done";

// 10x14 pixel character. k outline, s skin, h hair, c clothes, d dark clothes, . empty.
const CHAR: string[] = [
  "...kkkk...",
  "..khhhhk..",
  ".khhhhhhk.",
  ".khssssdk.",
  ".ksksskdk.",
  ".kssssssk.",
  "..kssssk..",
  "..kkccKk..",
  ".kccccccck",
  "kcccccccck",
  "kcckccckck",
  "ksskccksk.",
  ".kkkccckk.",
  "....kkkk..",
];

// 12x10 props that sit on the desk, one per phase.
const PROPS: Record<string, string[]> = {
  inventory: ["............", ".kkkkkkkkkk.", ".kwkwkwkwkk.", ".kccccccccck", ".kwkwkwkwkk.", ".kkkkkkkkkk.", "............", "............", "............", "............"],
  creative: ["............", ".kkkkkkkkkk.", ".kwwwwwwwwk.", ".kwckwwcwwk.", ".kwwwwwkwck.", ".kwcwwwwwwk.", ".kkkkkkkkkk.", "............", "............", "............"],
  edit: ["............", ".kkkkkkkkkk.", ".kccwwwwwwk.", ".kwwkkccwwk.", ".kccccwwwwk.", ".kkkkkkkkkk.", "............", "............", "............", "............"],
  qa: ["............", "...kkkkk....", "..kwwwwwk...", "..kwwwwwk...", "..kwwwwwk...", "...kkkkkkk..", ".......kkkk.", "........kkk.", "............", "............"],
  copy: ["............", ".kkkkkkkkkk.", ".kwwwwwwwwk.", ".kwkwkwkwwk.", ".kwwwwwwwwk.", ".kkkkkwkkkk.", "......kk....", ".....k......", "............", "............"],
  publish: ["............", ".kkkkkkkkkk.", ".kcccccccck.", ".kkkkkkkkkk.", ".kwkwkwkwkk.", ".kwkwkwkwkk.", ".kwkwkwwwkk.", ".kkkkkkkkkk.", "............", "............"],
};

function Bitmap({ rows, colors, size }: { rows: string[]; colors: Record<string, string>; size: number }) {
  const rects: ReactElement[] = [];
  rows.forEach((row, y) => [...row].forEach((ch, x) => { if (ch !== "." && colors[ch]) rects.push(<rect key={`${x}-${y}`} x={x} y={y} width={1} height={1} fill={colors[ch]} />); }));
  return <svg viewBox={`0 0 ${rows[0].length} ${rows.length}`} width={size * rows[0].length} height={size * rows.length} shapeRendering="crispEdges" aria-hidden="true">{rects}</svg>;
}

export type Station = {
  phase: string;
  label: string;
  agent: string;
  color: string;
  hair: string;
  state: StationState;
  doing: string;
  delivered?: string;
};

const STATE_WORD: Record<StationState, string> = { idle: "Available", working: "Working", reviewing: "Reviewing", waiting: "Waiting for you", blocked: "Blocked", failed: "Failed", done: "Done" };

export function ProductionFloor({ stations, onOpen }: { stations: Station[]; onOpen: (phase: string) => void }) {
  // Animations run only while the window is visible and only for stations that are really busy.
  const [visible, setVisible] = useState(!document.hidden);
  useEffect(() => {
    const f = () => setVisible(!document.hidden);
    document.addEventListener("visibilitychange", f);
    return () => document.removeEventListener("visibilitychange", f);
  }, []);
  return (
    <div className="cmp-floor" data-live={visible ? "1" : "0"} role="list" aria-label="Production floor">
      {stations.map((s) => (
        <button key={s.phase} className="cmp-station" data-state={s.state} role="listitem" onClick={() => onOpen(s.phase)} aria-label={`${s.label}: ${s.agent}, ${STATE_WORD[s.state]}. ${s.doing}`}>
          <span className="cmp-badge" aria-hidden="true">{s.state === "waiting" ? "!" : s.state === "blocked" || s.state === "failed" ? "x" : s.state === "done" ? "ok" : ""}</span>
          <span className="cmp-char">
            <Bitmap rows={CHAR} size={4} colors={{ k: "#151922", s: "#f0c9a0", h: s.hair, c: s.color, K: "#151922", d: "#151922" }} />
          </span>
          <span className="cmp-desk">
            <span className="cmp-prop"><Bitmap rows={PROPS[s.phase] ?? PROPS.inventory} size={3} colors={{ k: "#151922", w: "#ffffff", c: s.color }} /></span>
          </span>
          <span className="cmp-station-label">{s.label}</span>
          <span className="cmp-station-agent">{s.agent} · <b>{STATE_WORD[s.state]}</b></span>
          <span className="cmp-station-doing">{s.doing}</span>
          {s.delivered ? <span className="cmp-station-delivered">Delivered: {s.delivered}</span> : null}
        </button>
      ))}
    </div>
  );
}

/** Phase state from the backend to the visible state of the character. */
export function stationState(phase: string, state: string, hasBlocker: boolean): StationState {
  switch (state) {
    case "running": return phase === "qa" ? "reviewing" : "working";
    case "review": return "waiting";
    case "blocked": return "blocked";
    case "failed": return "failed";
    case "rejected": return "failed";
    case "approved": return "done";
    default: return hasBlocker ? "idle" : "idle";
  }
}
