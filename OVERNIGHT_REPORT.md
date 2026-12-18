# Studio OS — Overnight Build Report

**Date:** 2026-12-18 (overnight build session)
**Status:** Working application, running. All P0–P5 priorities have a functional implementation.

---

## What was implemented

### P0 — Desktop application shell
- Tauri 2 app ("Studio OS", `com.joseblas.studio-os`), 1440x900 window, overlay title bar.
- Sidebar navigation across 9 views: Studio, Projects, Tasks, Agents, Control Room, Clients, Calendar, Ideas, Settings.
- Persistent local data in SQLite (`~/Library/Application Support/studio-os/studio-os.db`), WAL mode.
- Design system: dark warm-neutral theme, amber accent, department colour language, consistent components (cards, badges, modals, kanban, stat chips, toasts).
- Empty states in every list view.

### P1 — Living 3D studio
- Interactive isometric Three.js scene (orthographic camera, OrbitControls with damping and clamped angles).
- Six departments as distinct rooms on a 3x2 floor plan: Game Lab, Video Production, App Factory, Design Studio, Client Services, Media & Social. Each has coloured floor inlay, walls with emissive accent strips, desks, monitors with animated "code" screens, chairs, a plant, and department-specific props (arcade cabinet + floating pixel cubes, camera tripod + light panel, server rack with blinking LEDs + whiteboard, drafting table + swatch wall, sofa + rug, ring light + phone tripod).
- Nine agent characters (capsule bodies, visor bands, halo indicators) seated at desks with idle bobbing, head turns, and faster typing animation + halo when working.
- Clickable rooms (selection ring + department panel with projects/agents/tasks) and clickable agents (agent panel with assigned tasks and a "give a task" action). Hover highlighting on room inlays.
- Lighting: hemisphere + shadow-casting key light + cool fill + per-room coloured point lights. ACES tone mapping, fog, floating activity particles above departments with active work.
- Camera: default isometric view, zoom/pan/rotate, "focus department" recentres the camera.

### P2 — Studio management
- Full CRUD for projects (name, department, status, client, priority, description), tasks (project, agent assignment, priority, status), clients, ideas, calendar events.
- Kanban board (backlog / assigned / running / review / done) with one-click status advance and agent-run trigger.
- Month calendar with deadlines, calls, publishes, milestones; add/delete events.
- Ideas backlog with spark → exploring → parked cycling.
- Sample data seeded on first launch (6 projects, 14 tasks, 4 clients, 5 ideas, 4 calendar events, 4 historical runs, 9 agents). Every sample row carries `is_sample = 1` and shows a "sample" badge in the UI. Settings offers "clear samples" and "reset to samples".

### P3 — AI agent system
- Agent registry with nine agents and genuinely distinct responsibilities: Vera (Studio Director), Atlas (Producer), Sage (Researcher), Pixel (Designer), Forge (Developer), Reel (Video Creator), Bits (Game Developer), Sentinel (QA), Bridge (Account Manager).
- Provider abstraction (`AgentProvider` trait) with two implementations:
  - **SimulationProvider** — fully working, clearly labelled ("SIMULATED OUTPUT — no real model was called"). This is the default and what all current runs use.
  - **OpenAiCompatProvider** — real HTTP adapter (any OpenAI-compatible endpoint) via ureq. Used only when an API key is configured in Settings. Not exercised tonight (no key available); it is implemented but untested against a live endpoint.
- Autonomy model: L0/L1 runs finish as `awaiting_approval` (director must approve/reject in the Control Room); L2/L3 runs complete directly. Level is configurable per the global setting.
- Task assignment model: tasks carry an assigned agent; runs link agent ↔ task ↔ project.

### P4 — Production control room
- Stats: running now, awaiting approval, completed, failed, tokens used, cost.
- Run feed with live progress, simulated/live badges, approve/reject actions, output display, token and cost readouts.
- Measured vs estimated is always distinguished: simulated runs show "(est.)" and a "SIMULATED" badge; `cost_measured` flag drives the label. No token usage or cost is ever invented for live runs unless the provider returns usage.
- Agent status board and project health bars.

### P5 — Business and creative operations
- Client list + detail pane with linked projects.
- Content calendar (see P2).
- Ideas/creative backlog (see P2).
- Production overview via Control Room.

---

## What actually works (verified)

| Check | Result |
|---|---|
| `cargo build` | Compiles clean (debug) |
| `cargo test` | **7/7 tests pass** (DB seeding, sample flagging, settings roundtrip, seed idempotency, simulation labelling, provider fallback logic) |
| `npm run build` (tsc + vite) | Compiles clean, no TypeScript errors |
| App launch (`npm run tauri dev`) | Starts and stays running; webview console confirms Three.js initialised (no JS errors in logs) |
| Database | Created and seeded on first launch; verified via sqlite3: 6 projects, 14 tasks, 9 agents, 4 runs |
| Hot reload | Vite HMR + cargo watch both working during the session |

## What was NOT verified (honest limitations)

- **Visual quality of the 3D scene.** I cannot see the screen from this environment. The scene compiles, initialises and renders without console errors, but the actual look (proportions, lighting balance, label legibility) has not been eyeballed. Expect to tune colours/positions on first look.
- **Click interactions in the running app** (room selection, agent panels, kanban buttons) — logic reviewed and wired, but not clicked through live.
- **Agent run event flow end-to-end in the UI** — the Rust emit → frontend listen → `finish_run` persist path is implemented and unit-covered on the Rust side, but a full click-through was not possible.
- **Live OpenAI-compatible provider** — implemented, not tested against a real endpoint (no API key available tonight).
- **Release build / .app bundle** — not built; debug dev mode is what was verified.

## What was simulated

- All agent "work" tonight runs through the SimulationProvider. Outputs are prefixed with an explicit simulated label, runs carry `mode = "simulated"`, and the UI badges them "SIMULATED". Token counts and costs from simulation are estimates and labelled as such. Nothing simulated is presented as real AI execution.

## Architecture decisions

1. **Tauri 2 + React + TypeScript** — standard, well-trodden desktop stack; Rust core keeps business logic native and testable.
2. **Three.js (web renderer) instead of a Rust-native engine** — the practical choice: mature raycasting, OrbitControls, instant iteration on stylised low-poly art. A Rust engine would have spent the night on renderer plumbing instead of product.
3. **SQLite via rusqlite (bundled)** — zero external services, single-file local storage, trivially backed up.
4. **Event-driven agent runs** — Rust threads emit `agent://run-update`; the frontend persists terminal states through `finish_run`. Keeps the DB write path on the command side and the UI reactive.
5. **Provider trait with simulation default** — honest by construction: the app never claims live execution unless a key is configured and the live adapter is used.
6. **Sample data flagged, not hidden** — `is_sample` column + UI badges + clear/reset controls, so the studio is never an empty shell without confusing sample rows for real ones.

## Important files

```
src-tauri/src/
  lib.rs        — app builder, state, command registration
  db.rs         — SQLite schema, migrations, seed data (+ unit tests)
  commands.rs   — all Tauri commands (CRUD, runs, approvals, settings)
  agents.rs     — AgentProvider trait, SimulationProvider, OpenAiCompatProvider, run spawner (+ tests)
  models.rs     — shared serde types
src/
  App.tsx       — shell, navigation, run-event listener, toast system
  api.ts        — typed invoke wrappers
  studio/
    scene.ts    — Three.js scene: camera, lights, rooms, agents, interaction, animation
    props.ts    — furniture, agents, department props, canvas textures
    departments.ts — department definitions and floor plan
  views/        — one file per view (Studio, Projects, Tasks, Agents, ControlRoom, Clients, Calendar, Ideas, Settings)
  styles.css    — design system
```

## How to launch

```bash
cd /Users/joseblas/studio-os
npm run tauri dev
```

The app is currently running from this session (dev mode). Data persists between runs.

## Known bugs and limitations

- API key (when configured) is stored in plaintext in the local SQLite file. Acceptable for local-first single-user, but should move to the OS keychain.
- Default Tauri icons; no custom branding yet.
- No frontend tests; Rust tests cover DB and provider logic only.
- Window drag area is limited to the title bar strip (overlay style); no custom drag region in the content.
- 3D scene has no post-processing (bloom/DOF); screens and halos use emissive materials as a cheap approximation.
- Agent runs are fire-and-forget threads; no cancellation, no queue, no persistence of in-flight runs across app restarts (a run interrupted by quit stays "running" in the DB until approved/rejected or cleared).
- Calendar is month-grid only; no week/day view, no recurrence.
- Single window; no multi-window or department-focused windows.

## Recommended next steps

1. **Visual pass on the 3D studio** — sit in front of it, tune camera framing, light intensities, room proportions, label sizes; add subtle bloom for screens/halos.
2. **Custom app icon and branding** (the identity is currently the default Tauri logo).
3. **Run persistence**: on startup, mark orphaned "running" runs as failed/interrupted; add run cancellation.
4. **Local model support**: Ollama adapter behind the same `AgentProvider` trait (the abstraction is ready for it).
5. **CLI agent integration**: a provider that shells out to a configured CLI agent, with the same approval gating.
6. **Project-level context packs**: give agents real project context (files, briefs, past runs) instead of a one-line prompt.
7. **Frontend tests** (vitest + testing-library) for the run-event flow and CRUD forms.
8. **Release build + code signing** and a proper icon set for bundling.
9. **Autonomy L3**: coordinated multi-agent production (task decomposition across agents, dependency ordering).

## Realistic quality assessment

This is a **functional vertical slice, not a finished product**. The architecture is sound and every priority area has working code: the app launches, data persists, the 3D studio exists and is interactive, agents can be given tasks and their runs are tracked with honest simulated/live labelling. The main gaps are polish (visual tuning, branding), robustness (run persistence, cancellation), and verification depth (no live click-through or live-provider test was possible tonight). Expect the first hour of use to be spent adjusting the 3D scene's look and fixing small interaction bugs, not building foundations.