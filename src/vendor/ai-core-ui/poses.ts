// What a character does, as data. Pure, so every app animates the same way and it can be tested.
// Rule for hosts: a mode must come from a real event. A character that works is really working.

export type CharacterMode =
  | "idle" | "sleeping" | "waking" | "waiting" | "inspecting" | "thinking" | "working" | "reviewing" | "asking" | "ready" | "failed";

export const WORKING_MODES: CharacterMode[] = ["working", "inspecting", "thinking", "reviewing"];
export const isBusy = (mode: string): boolean => (WORKING_MODES as string[]).includes(mode);

/** [x, y, hand on top] of a 2x4 pixel arm. */
export type Arm = [number, number, boolean];

export interface Pose {
  /** Pixels the whole figure moves down or sideways in this frame. */
  dy: number;
  dx: number;
  eyes: "open" | "closed";
  arms: [Arm, Arm];
  legs: 0 | 1 | 2;
  prop: "none" | "laptop" | "paper";
  /** Laptop glow or paper line that changes between frames. */
  tick: number;
  bubble: "" | "dots" | "ask" | "check" | "cross" | "sleep";
}

const REST: [Arm, Arm] = [[1, 8, false], [9, 8, false]];
const UP: [Arm, Arm] = [[-1, 6, true], [11, 6, true]];

/** The figure at a frame. Four frames a second, stepped like a game, never tweened. */
export function poseFor(mode: string, frame: number, seed = 0): Pose {
  const f = frame + (seed % 7);
  const base: Pose = { dy: 0, dx: 0, eyes: f % 14 === 0 ? "closed" : "open", arms: REST, legs: 0, prop: "none", tick: f % 4, bubble: "" };
  switch (mode) {
    case "working":
      return { ...base, prop: "laptop", dy: f % 4 === 0 ? 1 : 0, arms: f % 2 ? [[2, 9, false], [8, 8, false]] : [[2, 8, false], [8, 9, false]] };
    case "thinking":
      return { ...base, arms: [REST[0], [8, 5, true]], bubble: "dots", dy: f % 8 < 4 ? 0 : 1 };
    case "inspecting":
      return { ...base, legs: f % 2 ? 1 : 2, dx: [-2, -1, 0, 1, 2, 1, 0, -1][f % 8], dy: f % 2 };
    case "reviewing":
      return { ...base, prop: "paper", arms: [[2, 9, false], [8, 9, false]], dy: f % 10 === 0 ? 1 : 0 };
    case "asking":
      return { ...base, arms: [REST[0], f % 2 ? [9, 4, true] : [10, 4, true]], bubble: "ask" };
    case "ready":
      return { ...base, arms: UP, dy: f % 2 ? -1 : 0, bubble: "check" };
    case "waking":
      return { ...base, arms: UP };
    case "failed":
      return { ...base, eyes: "closed", dy: 1, bubble: "cross" };
    case "sleeping":
      return { ...base, eyes: "closed", dy: f % 8 < 4 ? 0 : 1, bubble: "sleep" };
    case "waiting":
      return { ...base, bubble: "dots", tick: 3 };
    default:
      return base;
  }
}

export interface CharacterLook {
  hair: string;
  skin: string;
  clothes: string;
  style: 0 | 1 | 2;
}

const HAIR = ["#2b2320", "#5a3a24", "#8a5a2e", "#c79a4b", "#7d7f86", "#3a2f4a", "#a14a2e"];
const SKIN = ["#f3cfa8", "#e6b58a", "#c98f63", "#9a6844", "#74492f"];

export function seedOf(id: string): number {
  let h = 2166136261;
  for (let i = 0; i < id.length; i++) h = Math.imul(h ^ id.charCodeAt(i), 16777619);
  return h >>> 0;
}

/** The same id always looks the same, in every app. */
export function characterLook(id: string, clothes: string): CharacterLook {
  const s = seedOf(`${id.toLowerCase()}#324`); // the salt spreads the first five leads over hair, skin and style
  const skin = (s >>> 5) % SKIN.length;
  const hair = s % HAIR.length;
  // Mid browns disappear on darker skin.
  return { hair: skin >= 2 && (hair === 1 || hair === 2) ? HAIR[0] : HAIR[hair], skin: SKIN[skin], clothes, style: ((s >>> 11) % 3) as 0 | 1 | 2 };
}
