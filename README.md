# Studio OS

A local-first desktop app for running a small creative studio. You are the director;
seven rooms each have a persistent chat, projects, tasks and agents. No cloud, no
accounts, no telemetry. All data lives in a local SQLite file.

## Launch

```bash
npm install        # first time only
npm run tauri dev  # development mode
npm run tauri build -- --debug --bundles app   # debug .app bundle
```

Tests: `npm run test` (Vitest), `npx tsc --noEmit`, `cargo test --manifest-path src-tauri/Cargo.toml --lib`.
CI runs the same three on every push and pull request.

## What is inside

- **Studio**: an isometric 3D floor, a Control Room and a Calendar. Agents show as working
  while a run or a room chat answer is in flight.
- **Seven rooms**: Game Lab, Video Production, App Factory, Design & Research,
  Client Services & Business, Media & Social, AI Lab. Settings sits at the bottom of the sidebar.
- **Room chat**: one shared router for every room. It picks the owning room, an existing agent,
  and a local model ranked by AI Lab benchmark scores. It never invents agents or skills, never
  uses paid or remote models unless you allow it, and cannot execute work: it proposes, and you
  create tasks.
- **Projects with an adapter**: Cuentacolores is read from `~/Estudio/proyectos/cocina-demo`
  (read-only: Studio OS never writes, commits or pushes there). Its state, queue, visual
  production, development facts and knowledge are shown with the project's own claims kept
  separate from anything Studio OS verified.
- **AI Lab**: model registry, benchmarks, and a Routing tab (providers, policy, measured usage,
  routing history). Rooms use these services; nothing is configured per room.
- **Agents and runs**: autonomy levels L0 to L3. Without a live provider a run is a clearly
  labelled DRY RUN: no model is called, and no tokens or cost are recorded. Live runs record
  only what the provider reports. Cost is never computed from a flat rate.

A fresh install starts empty. Nothing is seeded.

## Data and secrets

- Database: `~/Library/Application Support/studio-os/studio-os.db`. Before a schema migration the
  app copies it to `studio-os.db.bak-before-NNNN`.
- `STUDIO_OS_DATA_DIR` overrides the data folder (use it to test against a copy).
- The OpenAI-compatible API key is stored in the macOS Keychain, is write-only in Settings, and
  is never sent to the webview. A legacy plaintext key is moved to the Keychain on startup.

## Architecture

- Rust core (Tauri 2) in `src-tauri/src/`: `db.rs` (schema and migration runner), `chat.rs`
  (routing and chat), `adapters.rs` and `project_intel.rs` (read-only project scanning),
  `agents.rs` (providers, run persistence), `lab.rs` (AI Lab), `secrets.rs` (Keychain).
- Migrations in `src-tauri/migrations/`, applied once each in their own transaction.
- Frontend in `src/`: views in `src/views/`, components in `src/components/`, the Three.js
  stage in `src/studio/`, label helpers in `src/lib/honesty.ts`.
- Events: `agent://run-update` for runs and `chat://update` for chat answers. Rust writes the
  terminal state before emitting; the frontend only displays and refetches.

Design notes: `docs/design/`. Architecture and handoff: `docs/architecture/`.

## Releases and updates

In-app updates (Settings > About) are verified with a signing key. See `docs/RELEASING.md` and
`CHANGELOG.md`.
