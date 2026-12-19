# Studio OS

A personal operating system for running an independent creative studio, as a living
3D environment where you are the Studio Director and AI agents work across departments.

Local-first desktop app. No cloud, no accounts, no telemetry. All data lives in a
local SQLite file.

## Launch

```bash
cd studio-os
npm install        # first time only
npm run tauri dev  # development mode (hot reload)
```

Production build:

```bash
npm run tauri build   # creates a .app bundle under src-tauri/target/release/bundle/
```

## What is inside

- **Studio** — an interactive isometric 3D studio with six departments
  (Game Lab, Video Production, App Factory, Design Studio, Client Services,
  Media & Social), animated agent characters, clickable rooms and agents.
- **Projects / Tasks** — full CRUD with kanban board, agent assignment and
  agent-run triggering.
- **Agents** — nine agents with distinct roles, autonomy levels (L0–L3) and a
  provider abstraction. Ships with a clearly labelled simulation provider; an
  OpenAI-compatible live provider can be configured in Settings.
- **Control Room** — run feed, approvals, token/cost visibility (measured vs
  estimated is always distinguished), agent and project health.
- **Clients / Calendar / Ideas** — the business and creative operations layer.
- **Settings** — autonomy level, provider mode, API key, sample data management.

Sample data is seeded on first launch and marked with a `sample` badge
everywhere. Clear or reset it from Settings.

## Data location

`~/Library/Application Support/studio-os/studio-os.db`

## Architecture

- Rust core (Tauri 2): `src-tauri/src/` — `db.rs` (SQLite schema + seed),
  `commands.rs` (Tauri command API), `agents.rs` (provider abstraction +
  simulation engine), `models.rs` (shared types).
- TypeScript frontend: `src/` — React views in `src/views/`, the Three.js
  studio in `src/studio/` (`scene.ts`, `props.ts`, `departments.ts`).
- Events: the Rust agent threads emit `agent://run-update`; the frontend
  listens, persists terminal states via `finish_run`, and refreshes.

See `OVERNIGHT_REPORT.md` for the build report, known limitations and next steps.
## Releases and updates

Version 0.2.0 adds in-app updates (Settings > About) verified with a signing key. See `docs/RELEASING.md` for the signing setup, required GitHub secrets and the release steps, and `CHANGELOG.md` for what changed.
