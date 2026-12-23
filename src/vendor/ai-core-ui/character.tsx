import type { ReactElement } from "react";
import { useSyncExternalStore } from "react";
import { characterLook, poseFor, seedOf, type Arm, type Pose } from "./poses";

const INK = "#151922";

// One clock for every character on screen. It stops when nobody is watching.
let frame = 0;
let timer: ReturnType<typeof setInterval> | null = null;
const subs = new Set<() => void>();
const still = () => typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
function subscribe(cb: () => void) {
  subs.add(cb);
  timer ??= setInterval(() => {
    if (document.hidden || still()) return;
    frame++;
    subs.forEach((s) => s());
  }, 250);
  return () => {
    subs.delete(cb);
    if (!subs.size && timer) {
      clearInterval(timer);
      timer = null;
    }
  };
}

const HEAD = [
  "...kkkkkk...",
  "..khhhhhhk..",
  ".khhhhhhhhk.",
  ".khhsssshhk.",
  ".khsssssshk.",
  ".khsssssshk.",
  "..kssssssk..",
  "...kssssk...",
];
const BODY = ["..kcccccck..", "..kcccccck..", "..kcccccck..", "..kddddddk..", "...kppppk..."];
const LEGS = [
  ["...kppppk...", "...kpkkpk...", "...kk..kk..."],
  ["...kppppk...", "..kpk.kpk...", "..kk...kk..."],
  ["...kppppk...", "....kppk....", "....kkkk...."],
];

function dots(rows: string[], y0: number, fill: Record<string, string>, key: string): ReactElement[] {
  const out: ReactElement[] = [];
  rows.forEach((row, y) => {
    // Runs of the same colour are one rect: fewer nodes for a floor full of people.
    for (let x = 0; x < row.length; ) {
      let n = 1;
      while (row[x + n] === row[x]) n++;
      if (fill[row[x]]) out.push(<rect key={`${key}${x}.${y}`} x={x} y={y0 + y} width={n} height={1} fill={fill[row[x]]} />);
      x += n;
    }
  });
  return out;
}

function ArmShape({ arm: [x, y, up], c, s }: { arm: Arm; c: string; s: string }) {
  return (
    <g>
      <rect x={x - 0.5} y={y - 0.5} width={3} height={5} fill={INK} />
      <rect x={x} y={up ? y + 1 : y} width={2} height={3} fill={c} />
      <rect x={x} y={up ? y : y + 3} width={2} height={1} fill={s} />
    </g>
  );
}

export function Bubble({ kind, tick }: { kind: Pose["bubble"]; tick: number }) {
  if (!kind) return null;
  const tone = kind === "ask" ? "var(--aic-ask, #c63f17)" : kind === "check" ? "var(--aic-ok, #3b6a37)" : kind === "cross" ? "var(--aic-bad, #9a2a2a)" : "#ffffff";
  const ink = kind === "dots" || kind === "sleep" ? INK : "#ffffff";
  const px: [number, number][] =
    kind === "dots" ? ([[1, 2], [3, 2], [5, 2]] as [number, number][]).slice(0, tick === 3 ? 3 : tick + 1)
      : kind === "ask" ? [[3, 0], [3, 1], [3, 2], [3, 4]]
        : kind === "check" ? [[1, 2], [2, 3], [3, 2], [4, 1], [5, 0]]
          : kind === "cross" ? [[1, 0], [2, 1], [3, 2], [4, 3], [5, 4], [5, 0], [4, 1], [2, 3], [1, 4]]
            : [[2, 0], [3, 0], [4, 0], [4, 1], [3, 2], [2, 3], [2, 4], [3, 4], [4, 4]];
  return (
    <g transform="translate(11 -5)">
      <rect x={-1} y={-1} width={9} height={7} fill={INK} />
      <rect x={0} y={0} width={7} height={5} fill={tone} />
      <rect x={0} y={6} width={2} height={1} fill={INK} />
      {px.map(([x, y]) => <rect key={`${x}.${y}`} x={x} y={y} width={1} height={1} fill={ink} />)}
    </g>
  );
}

/** A person of the studio, 12 by 16 pixels, animated by what they are really doing. */
export function Character({ id, color, mode = "idle", size = 3, label, bubble = true }: { id: string; color: string; mode?: string; size?: number; label?: string; bubble?: boolean }) {
  const f = useSyncExternalStore(subscribe, () => frame, () => 0);
  const look = characterLook(id, color);
  const p = poseFor(mode, f, seedOf(id));
  const fill = { k: INK, h: look.hair, s: look.skin, c: color, d: `color-mix(in srgb, ${color} 70%, #000)`, p: "#39415a" };
  const seated = p.prop === "laptop";
  const [w, h] = [bubble ? 23 : 16, bubble ? 23 : 18];
  return (
    <svg className="aic-char" data-mode={mode} width={w * size} height={h * size} viewBox={`-2 ${bubble ? -6 : -1} ${w} ${h}`} shapeRendering="crispEdges" role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : true}>
      <g transform={`translate(${p.dx} ${p.dy})`}>
        {!seated && dots(LEGS[p.legs], 13, fill, "l")}
        {dots(BODY, 8, fill, "b")}
        {look.style === 1 && <><rect x={1} y={6} width={2} height={4} fill={INK} /><rect x={9} y={6} width={2} height={4} fill={INK} /><rect x={2} y={6} width={1} height={3} fill={look.hair} /><rect x={9} y={6} width={1} height={3} fill={look.hair} /></>}
        {look.style === 2 && <><rect x={4} y={-1} width={4} height={2} fill={INK} /><rect x={5} y={0} width={2} height={1} fill={look.hair} /></>}
        {dots(HEAD, 0, fill, "h")}
        {p.eyes === "open"
          ? <><rect x={4} y={5} width={1} height={1} fill={INK} /><rect x={7} y={5} width={1} height={1} fill={INK} /></>
          : <><rect x={3.5} y={5.4} width={2} height={0.6} fill={INK} /><rect x={6.5} y={5.4} width={2} height={0.6} fill={INK} /></>}
        {p.arms.map((a, i) => <ArmShape key={i} arm={a} c={color} s={look.skin} />)}
        {p.prop === "paper" && <><rect x={2} y={8} width={8} height={7} fill={INK} /><rect x={3} y={9} width={6} height={5} fill="#fff" />{[10, 11, 12].map((y, i) => <rect key={y} x={4} y={y} width={i === p.tick % 3 ? 2 : 4} height={0.6} fill="#8a90a0" />)}</>}
        {bubble && <Bubble kind={p.bubble} tick={p.tick} />}
      </g>
      {seated && (
        <g>
          <rect x={2} y={10} width={8} height={5} fill={INK} />
          <rect x={3} y={11} width={6} height={3} fill={p.tick % 2 ? "#5b647c" : "#6b7590"} />
          <rect x={5} y={12} width={2} height={1} fill={p.tick % 2 ? "#ffffff" : "#c9d4ff"} />
          <rect x={-1} y={15} width={14} height={1} fill={INK} />
          <rect x={0} y={15.4} width={12} height={0.6} fill="#a97c50" />
        </g>
      )}
    </svg>
  );
}
