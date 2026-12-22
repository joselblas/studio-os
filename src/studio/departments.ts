export interface Department {
  id: string;
  name: string;
  short: string;
  color: string;
  scope: string;
  x: number;
  z: number;
}

// Floor plan: 3 columns x 2 rows of 8x8 rooms with 2 unit gaps, centred on origin.
export const DEPARTMENTS: Department[] = [
  { id: "game", name: "Game Lab", short: "GAME", color: "#7a62ad", scope: "Game production: design, mechanics, characters, worlds, assets and engine work.", x: -10, z: -5 },
  { id: "video", name: "Video Production", short: "VIDEO", color: "#c2503f", scope: "Scripts, storyboards, editing workflows, assets and deliverables.", x: 0, z: -5 },
  { id: "app", name: "App Factory", short: "APP", color: "#2a8a91", scope: "Software architecture, development, debugging, tests and releases.", x: 10, z: -5 },
  { id: "design", name: "Design & Research", short: "DESIGN", color: "#c25f8a", scope: "Design systems, UX research, reviews, prototypes and design decisions.", x: -10, z: 5 },
  { id: "clients", name: "Client Services & Business", short: "CLIENTS", color: "#4d8754", scope: "Clients, proposals, communications, invoicing and business operations.", x: 0, z: 5 },
  { id: "media", name: "Media & Social", short: "MEDIA", color: "#c4962c", scope: "Content planning, social production, publishing and performance.", x: 10, z: 5 },
  { id: "ai", name: "AI Lab", short: "AI LAB", color: "#3f7cb0", scope: "Providers, models, benchmarks, routing, usage and costs.", x: 0, z: 15 },
];

/** The reception is part of the 3D floor but is not a room in the sidebar. */
export const RECEPTION: Department = { id: "studio", name: "Reception", short: "RECEPTION", color: "#2350e8", scope: "General requests, routed to the right room.", x: -10, z: 15 };
export const STAGE_ROOMS: Department[] = [...DEPARTMENTS, RECEPTION];

export const DEPT_MAP: Record<string, Department> = Object.fromEntries(
  DEPARTMENTS.map((d) => [d.id, d])
);

export const PROJECT_STATUSES = ["planning", "active", "review", "done", "paused"] as const;
export const TASK_STATUSES = ["backlog", "assigned", "running", "review", "done"] as const;