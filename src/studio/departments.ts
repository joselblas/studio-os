export interface Department {
  id: string;
  name: string;
  short: string;
  color: string;
  x: number;
  z: number;
}

// Floor plan: 3 columns x 2 rows of 8x8 rooms with 2 unit gaps, centred on origin.
export const DEPARTMENTS: Department[] = [
  { id: "game", name: "Game Lab", short: "GAME", color: "#8b5cf6", x: -10, z: -5 },
  { id: "video", name: "Video Production", short: "VIDEO", color: "#f43f5e", x: 0, z: -5 },
  { id: "app", name: "App Factory", short: "APP", color: "#06b6d4", x: 10, z: -5 },
  { id: "design", name: "Design Studio", short: "DESIGN", color: "#ec4899", x: -10, z: 5 },
  { id: "clients", name: "Client Services", short: "CLIENTS", color: "#10b981", x: 0, z: 5 },
  { id: "media", name: "Media & Social", short: "MEDIA", color: "#f59e0b", x: 10, z: 5 },
  { id: "ai", name: "AI Lab (R&D)", short: "AI LAB", color: "#22d3ee", x: 0, z: 15 },
];

export const DEPT_MAP: Record<string, Department> = Object.fromEntries(
  DEPARTMENTS.map((d) => [d.id, d])
);

export const PROJECT_STATUSES = ["planning", "active", "review", "done", "paused"] as const;
export const TASK_STATUSES = ["backlog", "assigned", "running", "review", "done"] as const;