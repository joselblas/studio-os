# OpenCode handoff: Studio OS production control plane

Date: 2026-12-20, revision 2 (owner decisions applied). Full reasoning and data model: `2026-12-20-architecture-and-handoff.md` (ARCH below). Read this file first. Section 0 of ARCH holds the approved decisions; this file restates what you need to act on them.

## Ground rules

- Repo: `/Users/joseblas/studio-os`. Local branch `master` with its existing upstream. Do not rename the branch, change remotes, commit or push. The owner commits and pushes. Leave your work in the working tree and describe it.
- Dependencies approved: `vitest` (dev) and a Keychain crate (`keyring`, macOS native backend only). Nothing else without asking: no direct `tokio`, no React Three Fiber, no second HTTP client, no hashing crate unless one is already in `Cargo.lock`.
- No fake providers, agents, data or success. Seed nothing beyond the existing `seed_core`.
- Cuentacolores is `~/Estudio/proyectos/cocina-demo`. It is read-only for Studio OS. Never open it for writing, never run its tools (Hub image generation, pipeline, `npm run check`), never touch its git state. Another OpenCode session is active in it. `~/Sites/cuentacolores` is not the active project: ignore it. Tests use fixture trees under `src-tauri/tests/fixtures/`, never the real repo.
- The live database `~/Library/Application Support/studio-os/studio-os.db` is real and must be preserved whole: 82 benchmark runs, hidden demo rows (6 projects, 14 tasks, 4 clients, 5 ideas, 4 calendar events, 4 simulated runs). Do not delete, reset or clean anything in it. Develop and test against copies (`sqlite3 <db> ".backup <copy>"`) or temp dirs. Any demo-data cleanup is a future separate, reversible, explicitly approved operation, not a task here.
- Text style in code and docs: no em dashes, no emojis.

## What already exists (do not rebuild)

- Tauri 2 app, SQLite via `rusqlite` in one `Mutex<Connection>`, WAL: `src-tauri/src/db.rs`, `commands.rs`, `models.rs`, `lib.rs`.
- AI Model Lab: discovery, sequential cancellable queue, OpenCode subprocess execution with JSON event parsing, watchdog timeout and kill, retry classification, scoring, source-labelled metrics, `intelligence()` recommendations: `lab.rs`, `lab_scenarios.rs`, `lab_commands.rs`, `LabView.tsx`. This is the execution engine for P3.
- Release, signing, updater: `.github/workflows/release.yml`, `docs/RELEASING.md`, `scripts/check-version.mjs`, Settings > About. Working. Do not touch except to add `ci.yml` beside it.
- Settings tabs, usage summary, workspace info: `settings_commands.rs`, `SettingsView.tsx`.
- 3D studio: `src/studio/scene.ts`, `props.ts`, `departments.ts`, `StudioView.tsx`. Seven rooms. No redesign before P4 is done.
- Measured/estimated/unavailable vocabulary from the Lab metrics. Reuse it.

## What must be preserved

- Command names and result shapes: `bootstrap` (minus secrets, P0-5), legacy CRUD, all `lab_*`, `app_info`, `usage_summary`, `workspace_info`.
- Existing tables and columns. Migrations are additive and numbered.
- Hidden-not-deleted behaviour of demo rows; `clear_sample_rows` semantics unchanged (do not call it).
- `cargo test` baseline: 30 passed, 3 ignored. Never edit an existing test to make it pass.
- Lab behaviour byte for byte when its code is moved (P3-2).

## Studio structure (decision 3)

Five departments: Game Lab (`game`), Video Production (`video`), App Factory (`app`), Design & Research (`design`), Client Services & Business (`clients`). Two cross-functional capability spaces, still real rooms: Media & Social (`media`), AI Lab (`ai`). Ids do not change. `departments.ts` gains `kind: "department" | "capability"`; display names for `design` and `clients` change. New projects choose one of the five departments; legacy `media`/`ai` project rows (including "AI Model TestSuite") stay valid.

## Prepared artifact

`src-tauri/migrations/0001_production_core.sql`: validated on a read-only backup copy of the real 0.2.1 database and on a fresh schema, including three dry-run containment triggers (ARCH section 7). Inert until P0-1 wires the runner. Edit it only if a test proves a defect, and say so.

## Task order

Do P0 fully before P1. Each task lists files and the tests that gate it.

### P0 Trust and reliability

- P0-1 Migration runner. `db.rs`: `schema_migrations` table, ordered embedded list (`include_str!("../migrations/0001_production_core.sql")`), file backup `studio-os.db.bak-before-0001` after `PRAGMA wal_checkpoint(TRUNCATE)` and before applying, one transaction per migration, abort startup with a clear error if the backup fails. Called from `init()` after `lab::migrate`. Tests: fresh equals upgraded `sqlite_master`; re-open is a no-op; a failing migration records nothing and leaves data intact; backup file exists and opens.
- P0-2 `production/status.rs`, `production/activity.rs`. Pure transition tables (brief, task, execution incl. `dry_run`, approval; ARCH section 6) and `activity::record(&Transaction, ...)`. Tests for every legal and illegal edge.
- P0-3 Honest execution state and dry run (decision 4). In `commands.rs`, `agents.rs`, `App.tsx`:
  - store the real mode (`live` or `dry_run`) at insert time (fixes D1);
  - rename SimulationProvider to DryRunProvider; it returns a fixed banner, no tokens, no cost, writes no usage, ends in status `dry_run`, never enters `awaiting_approval`, never touches a task's status;
  - remove the flat 0.00001 per-token cost everywhere; a real run without a provider usage block records `unavailable` (fixes D2);
  - exclude `dry_run`/`simulated` from completed counts, approvals queue and `usage_summary` totals; add a persistent "DRY RUN" badge in Control Room, Tasks and Agents views;
  - a dry run is available only when enabled in Settings, not by default.
  Tests: dry run writes no usage/approval/deliverable and ends `dry_run`; the DB triggers reject the same inserts; live mode stored correctly; `usage_summary` source strings correct.
- P0-4 Durable execution persistence and real progress (fixes D3, D4). Rust writes terminal state itself, in a transaction, before emitting; remove the frontend `finishRun` write path (`App.tsx` listener becomes a viewer that refetches). Startup recovery: `running`/`queued` rows become `interrupted`, agents become `idle`. Delete every `sleep` that exists only to emit canned messages. Progress text for a non-streaming provider is measured elapsed time ("waiting for provider, 12 s"); streaming progress from OpenCode events arrives in P3. Tests: recovery on a seeded DB; closing the "window" (no `finish_run` call) still leaves a terminal state.
- P0-5 Secure credentials (decision 5). New `secrets.rs` with `keyring`. Commands: `set_secret(name, value)`, `delete_secret(name)`, `secret_status(name)`; none returns a value. `bootstrap` drops `openai_api_key` and returns `openai_api_key_set`. Provider calls build credentials in Rust. One-time migration of a non-empty plaintext `settings.openai_api_key`: write to Keychain, read back and compare, then blank the setting; on any failure leave it untouched and surface the error. The live value is currently empty. Update `SettingsView.tsx` (lines about 151 to 212) to a write-only field with a "set / not set" indicator and remove the live-mode guard that reads the key. Tests: no command or payload contains a secret; migration order and failure path (use a mock store behind a small trait or an env override so tests never touch the real Keychain).
- P0-6 CSP. Replace `csp: null` in `src-tauri/tauri.conf.json` with the starting policy in ARCH section 11. Verify in `npm run tauri dev` and a release build: the 3D scene renders, Settings > About works, no CSP violations in the console. Loosen only what a failing load proves necessary; record each loosening and why.
- P0-7 Database safety rules. `delete_project` archives when history exists (uses `archived_at`, hidden from `bootstrap`); `update_task` status goes through `transition_task`; illegal transitions return a message the UI shows as a toast. Tests: archive keeps history; illegal edge rejected.
- P0-8 Typed API. Replace `any` in `api.ts` and `types.ts` for lab, settings and usage calls. `tsc --noEmit` clean.
- P0-9 Tests and CI. Install `vitest`; add `npm run test`. Add `src/lib/honesty.ts` (pure: run mode, status and measurement source to a user-visible label) with real tests ("DRY RUN" for `dry_run` and `simulated`, "estimated" for flat-rate cost, "unavailable" for null). Add `.github/workflows/ci.yml` running `npm ci`, `npx tsc --noEmit`, `npm run test`, `cargo test --manifest-path src-tauri/Cargo.toml` on push and pull_request. Do not change `release.yml`.
- P0-10 Docs. Update `README.md` to the real state (no seeded samples, seven rooms, Lab, dry run, Keychain). Leave `OVERNIGHT_REPORT.md` and `AI_MODEL_TESTSUITE_REPORT.md` untouched as history.

P0 exit: ARCH section 17, P0 list. App starts on a copy of the real database and on an empty one; the original live database file is byte-identical except for what the app itself writes at runtime (migration, backup file, `schema_migrations`).

### P1 Project intelligence (read-only)

- P1-1 `adapters/mod.rs`: `ProjectAdapter` trait, `ProjectSnapshot`, path-confinement helper (canonicalize, under-root, denylist). Tests incl. symlink escape.
- P1-2 `adapters/git.rs`: fixed read-only git commands with `GIT_OPTIONAL_LOCKS=0`. Tests on a temp repo: no `index.lock`, worktree unchanged, non-git folder returns `unavailable`.
- P1-3 `adapters/cuentacolores.rs` per ARCH section 9, tolerant `QUEUE.md` parser (pipe table, 58 KB, edited by another agent: malformed rows go to `warnings`). Tests on `src-tauri/tests/fixtures/cuentacolores/`. Never read `.env*`, token files or the Hub token.
- P1-4 `production/projects.rs`, `production/context.rs`, `production_commands.rs`: `register_project`, `scan_project`, `get_project_workspace`, `archive_project`; snapshots, context items with hash and `stale`, computed health. Register in `lib.rs`.
- P1-5 UI: department names and `kind` in `departments.ts`; `ProjectWorkspaceView.tsx` from `ProjectsView`; register form with a typed or pasted path; show instructions, git state, external tasks, missions, validation scripts (listed only, never executed), reports, health; handle `project://scan`.
Exit: ARCH section 17, P1 list. The owner runs the manual check that the real Cuentacolores repo is unchanged after a scan.

### P2 Planning lifecycle (works with no provider)

- P2-1 `production/briefs.rs`, `tasks.rs` (transition, dependency cycle check, criteria, readiness), `approvals.rs`; commands per ARCH section 10. After this, `approve_run` writes through `approvals` for real executions.
- P2-2 `decompose_brief`: takes a human-entered task list, creates tasks, criteria and dependencies in one transaction.
- P2-3 UI: briefs panel, task detail (criteria, dependencies, history from `activity`), approvals list in `ControlRoomView`. Kanban moves call `transition_task`.
Exit: ARCH section 17, P2 list. Brief to done works with every provider disabled.

### P3 Observable OpenCode execution control plane

- P3-1 Providers: `providers` rows from `lab::discover` and manual entry; `list_providers`, `set_provider_enabled`; nothing enabled by default.
- P3-2 Extract, do not copy: move `exec_opencode`, `Trace`, `Call`, `apply_event`, `opencode_config` from `lab.rs` to `exec/opencode.rs`; `lab.rs` imports them. Every `lab::` and `lab_scenarios::` test passes unmodified. No new provider or agent runtime, no trait until a second real backend exists. `OpenAiCompatProvider` stays where it is, disabled for task execution.
- P3-3 `exec/mod.rs`: start, cancel, retry, persist-then-emit with `execution_events` and `exec://event`; sandbox dir `<data_dir>/work/<execution_id>`; permission profiles `read_only` and `sandbox_write` enforced, `workspace_write` returns an error. Confirm the exact meaning of OpenCode's `--auto` before using it outside a throwaway fixture dir.
- P3-4 `start_execution`, `cancel_execution`, `retry_execution`, `get_execution`; usage rows with correct sources through `production/usage.rs`.
- P3-5 UI: assign agent and model from a task, live progress and events in the task and Control Room, usage per execution. Model suggestion from `lab::intelligence()` with its evidence label ("insufficient" is an acceptable and expected answer today), advisory only.
Exit: ARCH section 17, P3 list. Round 2 of the Lab is incomplete (remote models untested); do not treat Lab scores as settled.

### P4 Quality gates, artifacts, traceability

Validation runs only from adapter-discovered scripts a human marked allowed; review and approval gates; regeneration chained by `parent_run_id`; artifacts with hash, size and the approval that accepted them; `decisions`, `links`, `context_items` views. See ARCH sections 6 and 17.

### P5 3D connection

Only after P4. Pure `studio/bindings.ts` (Vitest-tested) feeding the existing scene; add scene handle methods without changing the existing three. Departments and capability spaces as in decision 3. No new environment or redesign.

## What must not be duplicated

- A second execution table (use `agent_runs`).
- A second model inventory (use `lab_models`; `providers` is the connection registry).
- A second approval mechanism (after P2, `approve_run` goes through `approvals`).
- A second subprocess runner or agent runtime (reuse the extracted OpenCode code).
- A second metric vocabulary: `measured`, `provider_reported`, `estimated`, `unavailable`.
- A second migration style: no new `CREATE TABLE IF NOT EXISTS` in `db.rs`; new schema goes in numbered files.

## Out of scope

Writing to any project repo, running Cuentacolores tools, any git commit or push from Studio OS or by you, clearing demo rows, new departments or custom workflows, a client portal, calendar sync, paid services, new API dependencies, R3F, Windows or Linux builds, cloud sync, changes to the updater or release workflow, 3D redesign.

## Files added by the architecture pass (uncommitted)

- `src-tauri/migrations/0001_production_core.sql`
- `docs/architecture/2026-12-20-architecture-and-handoff.md`
- `docs/architecture/2026-12-20-OPENCODE_HANDOFF.md`

## Definition of done for any task

`cargo test` green (baseline 30 passed, 3 ignored, plus new tests), `npx tsc --noEmit` clean, `npm run test` green once P0-9 lands, `node scripts/check-version.mjs` OK, app starts on a copy of the real database, and a short note lists files touched and what was verified versus not verified.
