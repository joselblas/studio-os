# Studio OS: architecture and production foundation

Date: 2026-12-20. Author: Claude (architecture pass). Implementer: OpenCode.
Companion file: `2026-12-20-OPENCODE_HANDOFF.md` (the short version, start there if you are implementing).

Revision 2 (2026-12-20): applies the product decisions approved by the owner. Section 0 lists them; where an earlier sentence conflicts with section 0, section 0 wins.

Everything below marked "verified" was checked by reading the code, running it, or querying the real database during this pass. Anything not checked is marked "not verified". Historical reports (`OVERNIGHT_REPORT.md`, `AI_MODEL_TESTSUITE_REPORT.md`) were treated as claims, not facts.

---

## 0. Approved product decisions (2026-12-20)

1. Cuentacolores canonical repository: `~/Estudio/proyectos/cocina-demo`. `~/Sites/cuentacolores` is an older project and is not the active one; adapters and tests ignore it. The integration is read-only. Cuentacolores is never modified, and its active OpenCode session is never interfered with.
2. Git: keep local branch `master` and its upstream as configured. No branch rename, no remote change, and no push by agents. Pushing is the owner's action.
3. Studio structure: all seven 3D rooms stay. Five organizational departments: Game Lab, Video Production, App Factory, Design & Research, Client Services & Business. Media & Social and AI Lab stay as cross-functional production capabilities (spaces), not departments and not removed.
4. Simulation: the simulation provider stays but is demoted to DRY RUN. It is never presented as real execution, never passes an acceptance gate, never produces fabricated usage measurements, never yields an apparently approved deliverable.
5. Dependencies approved, kept minimal: Vitest (dev) and an OS Keychain integration. Credentials are handled only by the Rust backend and never reach the WebView. Nothing else new (no direct `tokio`, no R3F).
6. Database: preserve all existing demo and hidden rows. No delete, reset or cleanup of the live database. Any future demo-data cleanup is a separate, reversible, explicitly approved operation.
7. First real provider: the existing OpenCode CLI integration. Reuse the current execution engine and the AI Model Lab. No parallel provider or agent runtime.

Priorities (replaces the earlier phase table in section 13):

- P0 Trust and reliability: secure credentials, correct CSP, honest real vs dry-run states, durable execution persistence independent of the window, real progress instead of canned messages, honest cost and usage labels, safe migration runner, CI and tests.
- P1 Project intelligence and read-only adapters.
- P2 Briefs, tasks, dependencies, approvals, persistent history.
- P3 Observable OpenCode execution control plane.
- P4 Quality gates, artifacts, traceability.
- P5 Connect production activity to the existing 3D studio. No 3D redesign before the production system works.


---

## 1. Repository and Git state (verified)

| Item | Value |
|---|---|
| Path | `/Users/joseblas/studio-os` |
| Remote | `https://github.com/joselblas/studio-os.git` (public) |
| Local branch | `master`, tracking `origin/main` |
| HEAD | `e6e29e9 chore: release 0.2.1` (identical to `origin/main`) |
| Working tree at start | clean, no stash, no untracked files |
| Other processes | an `opencode` session is active, but its cwd is `~/Estudio/proyectos/cocina-demo`, not this repo |
| Versions | 0.2.1 in `package.json`, `Cargo.toml`, `tauri.conf.json` (`check-version.mjs` OK) |
| GitHub releases | v0.2.0 and v0.2.1 exist; v0.2.1 has `.dmg`, `.app.tar.gz`, `.sig`, `latest.json` |

Git: per decision 2, `master` and its upstream stay exactly as configured. Nobody renames the branch, changes remotes or pushes except the owner. The earlier suggestion of `git push origin master:main` is withdrawn.

The user database is `~/Library/Application Support/studio-os/studio-os.db` (path hardcoded from `$HOME` in `lib.rs::dirs_next`). It was only ever opened read-only in this pass.

---

## 2. Existing product architecture (verified)

Single Tauri 2 app, about 8,300 lines of source. No workspace, no monorepo.

```
src/                          React 19 + TypeScript 6 + Vite 8, three 0.187 (imperative, no R3F)
  App.tsx                     shell, nav, one global `Bootstrap` object, listens to agent://run-update
  api.ts                      invoke() wrappers; lab/settings calls return `any`
  types.ts                    TS mirror of models.rs
  views/                      Studio, Projects, Tasks, Agents, ControlRoom, Lab, Clients, Calendar, Ideas, Settings
  studio/scene.ts props.ts    the 3D studio (505 + 447 lines), departments.ts (7 rooms, hardcoded)
src-tauri/src/
  lib.rs                      builder, plugin init, invoke handler list (single DB connection in Mutex)
  db.rs                       inline schema (CREATE TABLE IF NOT EXISTS + ALTER ignoring errors), seed, settings
  models.rs                   serde structs for the legacy CRUD
  commands.rs                 legacy CRUD for projects/tasks/clients/ideas/calendar, agent run launch/finish/approve
  agents.rs                   AgentProvider trait, SimulationProvider, OpenAiCompatProvider (ureq), spawn_agent_run
  lab.rs lab_scenarios.rs lab_commands.rs   AI Model TestSuite (1,488 + 594 + 93 lines)
  settings_commands.rs        app_info, usage_summary, workspace_info
src-tauri/tauri.conf.json     updater pubkey + GitHub endpoint, csp = null
.github/workflows/release.yml tag-triggered build, test, sign, publish (macOS arm64 only)
```

Runtime model: one `rusqlite` connection behind a `Mutex`, plain `std::thread` workers, `ureq` blocking HTTP, `tauri::async_runtime::spawn_blocking` in the Lab commands. No direct `tokio` dependency (Tauri brings its own runtime). Events: `agent://run-update` and `lab://update`.

Data flow today: the frontend calls `bootstrap` once and keeps the whole dataset in React state, reloading after each mutation.

### Database (verified from `db.rs`, `lab.rs`, and the live file)

Legacy: `projects, tasks, clients, ideas, agents, agent_runs, calendar_events, settings`.
Lab: `lab_models, lab_runs, lab_reviews`.
No foreign keys are declared anywhere (`PRAGMA foreign_keys=ON` is set but has nothing to enforce). No status CHECKs. No schema version table. `user_version` is 0.

Live DB contents: 7 projects (6 hidden demo rows with `is_sample=1`, plus the real "AI Model TestSuite"), 14 tasks (all demo), 9 agents, 4 agent_runs (demo), 13 lab_models, 82 lab_runs, 0 lab_reviews. The demo rows are hidden, not deleted, and `workspace_info` counts them as "sample rows".

---

## 3. Existing features and actual status

| Feature | Status | Evidence |
|---|---|---|
| Tauri shell, SQLite persistence, WAL | Works | `cargo test` 30 passed, 3 ignored (real-provider tests); `tsc --noEmit` clean |
| Sidebar, 10 views | Works (not visually inspected in this pass) | code read, builds |
| 3D studio | Works as a scene; data binding is thin | see section 14 |
| Projects/Tasks CRUD, kanban | Works, but no transition rules, no history, hard delete | `commands.rs` |
| Agents (9 seeded), autonomy L0-L3 | Works as a setting; semantics limited | `agents.rs` |
| Simulation provider | Works, clearly labelled | `agents.rs` test |
| OpenAI-compatible provider | Implemented, never exercised against a live endpoint (API key empty in the live DB) | `agents.rs`, DB |
| Control Room (run feed, approve/reject) | Works for simulated runs | `ControlRoomView.tsx` |
| Clients / Calendar / Ideas | CRUD works | code |
| AI Model Lab | Works end to end, real runs recorded | 82 runs in DB, lab and lab_scenarios unit tests pass |
| Settings tabs (6) | Implemented | `SettingsView.tsx` 610 lines, CHANGELOG 0.2.0 |
| Usage tab | Implemented, but contains a mislabelling (defect D2) | `settings_commands.rs` |
| Updater | Configured, signed releases exist; an actual 0.2.0 to 0.2.1 in-app install was not verified | `tauri.conf.json`, `gh release view` |
| Release workflow | Worked twice (v0.2.0, v0.2.1) | `gh release list` |

### Defects found (verified by reading code; none fixed in this pass)

- D1. `commands.rs::run_agent_task` always inserts `mode = 'simulated'` (line 643), even when the live provider is used. `finish_run` never corrects `mode`. Live runs are stored as simulated.
- D2. Cost honesty bug. `agents.rs:190` computes cost as a flat `(tokens_in + tokens_out) * 0.00001`, which is an estimate. `App.tsx` then calls `finishRun(..., measured = (mode === "live"))`, so a live run's estimated cost is stored with `cost_measured = 1`, and `usage_summary` reports it as "provider-reported". This violates the product's own measured/estimated rule.
- D3. Persistence depends on the webview. A run's terminal state is written only when the frontend receives `agent://run-update` and calls `finish_run`. If the window closes mid-run, the run stays `running` and the agent stays `working` forever. There is no startup recovery.
- D4. Fake progress: `spawn_agent_run` sleeps about 3.6 s emitting canned messages ("Reading project context...") regardless of what the provider is doing.
- D5. `bootstrap` returns every row of `settings`, including `openai_api_key`, to the webview. `tauri.conf.json` has `csp: null`. The key is stored in plaintext in SQLite.
- D6. `delete_project` hard-deletes tasks and leaves `agent_runs` pointing at a missing project. `update_task` accepts any status string.
- D7. `README.md` is stale: it says sample data is seeded on first launch and describes six departments and the simulation as the main provider. Since 0.2.0 a fresh install starts empty and there are seven rooms.
- D8. No CI on pull requests or pushes. Tests run only inside the tag-triggered release workflow. No frontend tests or test runner exist.
- D9. `lab.rs` hardcodes a LAN IP (`DEFAULT_RAYITO_URL = http://192.168.1.150:11434`) as default. It is overridable in settings, but it is a personal address in source.
- D10. The AI Lab project row is created in `projects` with `department = 'ai'`, so it appears as the user's only "real" project. Fine as a design (the Lab is a project), but it must be excluded from "empty studio" checks.

---

## 4. Existing unfinished work (verified)

- Benchmark Round 2 is incomplete. The DB has 12 round-2 runs: `rayito/qwen2.5-coder:7b` A-D completed (20.0, 26.7, 57.7, 20.0), `rayito/qwen3:8b` A-D completed (40.0, 53.3, 21.9, 37.0), `opencode/big-pickle` A-D all failed with `provider.free-limit: Free usage limit reached`. The nine remote candidates have no round-2 data. The Lab already classifies the quota failures as provider blocks, not model failures (`provider_blocked`). Round 1 has 64 completed, 6 failed. There are 0 human reviews.
- Rayito caveat recorded by the Lab itself: Ollama allocated a 4096-token context although 32768 was declared, so local scores are not context-matched with remote ones.
- Three `#[ignore]` tests need real providers and were not run.
- The 0.2.0 to 0.2.1 updater path was not verified end to end. Only macOS arm64 is built.
- `AI_MODEL_TESTSUITE_REPORT.md` and `OVERNIGHT_REPORT.md` are point-in-time and now stale (they predate rounds, intelligence, settings tabs). Keep as history; do not extend.
- No uncommitted work, stashes or branches exist. Nothing from earlier sessions is pending in this repo.

---

## 5. Target architecture

Principle: extend the working app in place. Three additions, in this order: a production domain layer, a project adapter layer, an execution layer. The 3D studio becomes a view over that data.

```
                  React views (Projects workspace, Briefs, Tasks, Approvals, Control Room, Studio 3D, Lab)
                                      |  typed api.ts            ^ events (exec://event, project://scan, lab://update)
  ---------------------------------------------------------------+--------------------------------------------
  Tauri commands:   commands.rs (legacy CRUD, kept)   production_commands.rs (new)   lab_commands.rs   settings_commands.rs
  ---------------------------------------------------------------------------------------------------------------
  production/   projects, briefs, tasks (+deps, criteria), approvals, decisions, context, usage, activity   <- state machines live here
  adapters/     ProjectAdapter trait; git (generic), cuentacolores                                           <- read-only
  exec/         OpenCode execution lifecycle (engine extracted from lab.rs, persist-then-emit); one backend, no trait until a second real backend exists
  lab.rs        benchmark + model intelligence (unchanged role, feeds model selection)
  ---------------------------------------------------------------------------------------------------------------
  db.rs         connection, versioned migrations (new), settings
  SQLite (app data dir)      project repos on disk (read-only)      <data_dir>/artifacts, <data_dir>/work (Studio OS owned)
```

Decisions on the technology direction, with reasons:

- Tauri 2, Rust core, SQLite, React/TS: keep. Already the stack.
- Tokio: do not add a direct dependency yet. Tauri already runs a Tokio runtime, and blocking work goes through `tauri::async_runtime::spawn_blocking` (the pattern in `lab_commands.rs`). Executions are subprocesses and short HTTP calls, which `std::thread` handles. Revisit when streaming HTTP is needed. If a direct `tokio` crate is wanted, ask first.
- React Three Fiber: do not migrate. The scene is 950 lines of working imperative Three.js with a small handle API (`setAgentWorking`, `focusDepartment`, `setSelectedDepartment`). A rewrite adds dependencies and risk for no production value. Extend the handle API instead (section 14). Revisit only if the scene needs React-driven composition.
- Approved dependencies (decision 5): `vitest` as a dev dependency for frontend unit tests, and a Keychain crate (`keyring` with only the macOS native backend enabled) in Rust. Add nothing else without asking.
- Filesystem and Git as sources of truth for projects: yes, via read-only adapters. The database stores registry, planning, history and snapshots of what adapters found, never the project's own files.
- Local-first: no new network service. Providers are the only outbound calls, each explicitly enabled.

Capability map against section 4 of the brief:

| Capability | Reuse | Add |
|---|---|---|
| A. Project intelligence | `projects` table, `workspace_info` | workspace path, adapter, `project_snapshots`, `context_items`, `milestones`, computed health, `activity` |
| B. Production management | `tasks`, kanban UI | `briefs`, `acceptance_criteria`, `task_dependencies`, transitions, deliverables as `artifacts.is_deliverable` |
| C. Agent orchestration | `agents`, `AgentProvider`, Lab discovery and model table | `providers`, `exec/` backends, lifecycle, retry chain, recovery, permission profiles |
| D. Context and knowledge | none | `context_items`, `decisions`, `links` |
| E. Quality and approval | `approve_run`, Control Room | `approvals`, validation runs, rejection and regeneration |
| F. Usage and resource intelligence | Lab metric source labels, `usage_summary` | `usage_records` with DB-enforced source labels |

---

## 6. Shared production data model

Principle: one new table only when no existing table can carry the concept.

| Concept in the brief | Resolution |
|---|---|
| projects | existing `projects`, extended (type, workspace_path, adapter_kind, adapter_config, goal, archived_at) |
| departments | NOT a table in 0001. Five organizational departments (Game Lab, Video Production, App Factory, Design & Research, Client Services & Business) plus two cross-functional capability spaces (Media & Social, AI Lab) stay code-defined in `departments.ts` (add a `kind: "department" \| "capability"` field; ids stay `game, video, app, design, clients, media, ai`; display names for `design` and `clients` change). New projects choose one of the five departments; existing rows with `media` or `ai` (the AI Model TestSuite project is `ai`) remain valid and render in their capability space. A table is justified only when departments become user-editable or carry workflow templates. |
| project_context | `context_items` (also covers evidence and lessons via `kind`) |
| briefs | new `briefs` |
| tasks | existing `tasks`, extended (brief_id, kind, position, blocked_reason, source, external_ref) |
| task_dependencies | new |
| acceptance criteria | new `acceptance_criteria` |
| agents | existing `agents`, extended (enabled, permission_profile, capabilities) |
| providers | new `providers` (existing `agents.provider` text and `lab_models.provider` map to `providers.id`) |
| executions | existing `agent_runs`, extended. Not renamed (a rename touches every query for no gain). |
| execution_events | new |
| artifacts | new (deliverables are artifacts with `is_deliverable = 1`) |
| approvals | new (supersedes the status-only approval hack on `agent_runs`) |
| decisions | new |
| usage_records | new, with measurement-source CHECK constraints |
| milestones | new |
| activity (audit) | new, append-only by trigger |
| links (traceability) | new generic edge table |
| project_snapshots | new, one JSON snapshot per adapter scan |
| workflows | deferred. Phase 2 uses task `kind` plus brief decomposition; workflow templates wait until two departments need them. |

### Relationships

```
projects 1-* briefs 1-* tasks 1-* acceptance_criteria
projects 1-* tasks            tasks *-* tasks (task_dependencies)
tasks 1-* agent_runs (executions) 1-* execution_events
agent_runs 1-* usage_records  agent_runs 0-1 agent_runs (parent_run_id: retry/regeneration chain)
agent_runs *-1 providers      agent_runs *-1 agents
agent_runs 1-* artifacts      tasks 1-* artifacts      projects 1-* artifacts
approvals -> (execution | task | artifact | brief | deliverable) by subject_type + subject_id
decisions, context_items: project-scoped or studio-wide (project_id NULL)
links: any entity to any entity (produced_by, evidences, decided_by, implements, supersedes, derived_from)
projects 1-* project_snapshots, milestones, activity
```

Primary keys are `TEXT` UUIDs (house style), except `execution_events (execution_id, seq)`. Foreign keys are declared on every new table and on the new REFERENCES columns added to `tasks` and `agent_runs`. History tables reference projects without cascade, so a project with history cannot be hard-deleted: the delete command must become an archive (`archived_at`). Pure children (criteria, dependencies, events, usage) cascade from their parent.

### Status machines (enforced in Rust in `production/status.rs`, pure functions, unit tested)

Brief: `draft -> ready -> decomposed -> in_progress -> delivered -> archived`. Also `ready -> draft`, any `-> archived`.

Task (keeps existing values, adds two): `backlog -> assigned -> running -> review -> done`; `review -> assigned` (changes requested); `any open -> blocked` and back (blocked_reason required); `backlog|assigned -> cancelled`. Guards: cannot start while a dependency is not `done`; cannot enter `done` unless every criterion is `passed` or `waived` and no approval is `pending` or `rejected`.

Execution (existing values kept, `done` stays the success term): `queued -> running -> done | failed | cancelled | timed_out | awaiting_approval`; `awaiting_approval -> approved | rejected`. A retry is a NEW row with `parent_run_id` set and `attempt + 1`. Startup recovery marks leftover `running`/`queued` rows `interrupted` and frees their agents. Dry runs (mode `dry_run`, legacy `simulated`) end in the separate terminal status `dry_run`: they never enter `awaiting_approval`, `approved` or `done`, never count as completed runs, and are excluded from every gate and aggregate (decision 4).

Approval: `pending -> approved | rejected | changes_requested | withdrawn`, terminal. `decided_by` is always `human` in the first release.

Every transition writes one `activity` row in the same transaction.

---

## 7. Required migrations

File prepared and validated: `src-tauri/migrations/0001_production_core.sql`. It is inert until the runner exists (task P0-1).

Validation done in this pass (no change to the live database; a read-only `.backup` copy in the scratchpad was used):
- Applied inside a transaction to a copy of the real 0.2.1 database with `foreign_keys=ON`: applied, `integrity_check` ok, `foreign_key_check` empty, existing row counts unchanged (7 projects, 82 lab runs).
- Applied to a fresh database built from the `migrate()` schema in `db.rs`: applied, FK check empty.
- Invariants confirmed by attempted violation: usage rows with a value but `unavailable` source are rejected; unknown source labels rejected; `activity` update and delete rejected; self-dependency rejected.
- Re-validated after the 2026-12-20 decisions, with three dry-run containment triggers added (`usage_no_dry_run`, `artifact_no_dry_run_deliverable`, `approval_no_dry_run`). Applied to a fresh read-only `.backup` copy of the live database and to a fresh schema: integrity ok, foreign key check empty, 82 lab runs and 7 projects unchanged, dry-run inserts rejected, real-run inserts accepted. The live database file was never written.
- The file is not idempotent

Strategy for the runner (task P0-1):
1. New table `schema_migrations(version INTEGER PRIMARY KEY, name TEXT, applied_at TEXT)`.
2. Existing inline `migrate()` and `lab::migrate()` remain as "version 0 baseline" and keep running first (they are idempotent). Do not rewrite them.
3. Numbered files `migrations/NNNN_name.sql` are embedded with `include_str!` in an ordered list, each applied once in one transaction.
4. Before applying any pending migration, copy the database to `studio-os.db.bak-before-NNNN` (run `PRAGMA wal_checkpoint(TRUNCATE)` first). Abort startup with a clear error if the backup fails.
5. Existing hard-delete code that conflicts with the new FKs must change in the same release: `delete_project` becomes archive when history exists.
6. Tests: fresh install equals upgraded 0.2.1 (compare `sqlite_master`), re-open is a no-op, failure inside a migration leaves the version unrecorded and the file untouched.

Not in 0001 on purpose: seeding anything, backfilling `approvals` from old runs (the live DB has no real pending runs), changing legacy status values, adding FKs to old columns (needs table rebuilds; do only if a defect appears).

---

## 8. Module and directory structure

New or changed files only, adapted to the real repo. Create a module in the phase that first needs it, not before.

```
src-tauri/
  migrations/0001_production_core.sql          [done, inert]
  src/
    db.rs                  [change] add run_migrations(); keep migrate()/seed()
    production/mod.rs      [new, P0]  re-exports
    production/status.rs   [new, P0]  transition tables as pure fns + tests
    production/activity.rs [new, P0]  record(tx, project, entity, action, actor, detail)
    production/projects.rs [new, P1]  register, archive, health (computed)
    production/briefs.rs   [new, P2]  briefs, decomposition into tasks (manual input first)
    production/tasks.rs    [new, P2]  transition_task, dependencies (cycle check), criteria, readiness
    production/approvals.rs[new, P2]  request/decide, task-done guard
    production/context.rs  [new, P1]  upsert from adapter files, staleness
    production/decisions.rs[new, P4]
    production/usage.rs    [new, P3]  record with source labels
    adapters/mod.rs        [new, P1]  trait ProjectAdapter, ProjectSnapshot, path confinement helper
    adapters/git.rs        [new, P1]  generic read-only git
    adapters/cuentacolores.rs [new, P1]
    exec/mod.rs            [new, P3]  start/cancel/retry, request/handle types, persist-then-emit (no trait: one backend)
    exec/opencode.rs       [new, P3]  MOVE exec_opencode, Trace, Call, apply_event, opencode_config out of lab.rs; lab.rs imports them
    (OpenAiCompatProvider stays in agents.rs, not an execution backend in this roadmap, not enabled; decision 7)
    secrets.rs             [new, P0]  Keychain get/set/delete behind Rust only; commands expose set and status, never the value
    production_commands.rs [new, P0+]
    agents.rs              [change, P0] SimulationProvider becomes DryRunProvider (no fabricated tokens or cost, banner output, status `dry_run`); canned sleeps removed; live OpenAI-compat path left as is and disabled for task execution
    commands.rs            [change, P0/P2] fix D1, D2, D5, D6; route task status through transition_task
    lib.rs                 [change] register new commands and managed state
src/
  api.ts                   [change, P0] typed responses for lab/settings (remove `any`), add production calls
  types.ts                 [change] new domain types mirroring Rust
  views/ProjectWorkspaceView.tsx [new, P1]  one project: context, snapshot, health, briefs, tasks, executions
  views/ApprovalsView.tsx  [new, P2 or fold into ControlRoomView]
  studio/bindings.ts       [new, P5]
.github/workflows/ci.yml   [new, P0]  cargo test + tsc on push and PR (no new dependencies)
docs/architecture/         this file, the handoff, later ADRs
```

Naming: keep `src-tauri/src/*.rs` flat for existing files. New directories only for the three new layers.

---

## 9. Project adapter contract

Goal: Studio OS coordinates a project without absorbing it. First release is strictly read-only.

```rust
// adapters/mod.rs
pub trait ProjectAdapter: Send + Sync {
    fn kind(&self) -> &'static str;                       // "git" | "cuentacolores"
    fn detect(&self, root: &Path) -> Detection;            // { matches: bool, confidence: f32, reason: String }
    fn scan(&self, root: &Path) -> Result<ProjectSnapshot, String>;
    // Deliberately no write, no execute. A later `validate(&self, root, script_id)` is added in P4,
    // runs only allowlisted scripts the adapter itself discovered, and needs a human opt-in per project.
}
```

`ProjectSnapshot` (stored as JSON in `project_snapshots.snapshot`; every item carries the `source` path it came from, and each section can be `unavailable` with a reason):

```
instructions:  [{ path, kind: claude_md|gemini_md|readme|doc, bytes, hash, excerpt }]
git:           { is_repo, branch, head, dirty_count, recent_commits[5], remote } | unavailable
tasks:         [{ external_ref, title, status: todo|doing|done|blocked, owner, depends[], source }]
missions:      [{ id, title, source, state }]               // adapter-specific "briefs in flight"
validation:    [{ id, command, source, read_only: true|false|unknown }]
reports:       [{ path, title, modified }]                  // recent implementation reports (md)
artifacts:     [{ path, kind: screenshot|image|build, modified }]   // referenced in place, never copied in P1
capabilities:  [{ id, source }]                             // e.g. "npm run check", "asset pipeline"
warnings:      [string]
```

Rules every adapter obeys:
- Resolve `root` with `canonicalize`; every path read must stay under it (reject symlink escapes). Reject a root that is not a directory.
- Denylist, never read: `.env*`, anything matching `*token*`, `*secret*`, `*.key`, `node_modules`, `.git` internals (use the `git` CLI instead), the Hub token files.
- Git is queried with fixed read-only subcommands only (`rev-parse`, `branch --show-current`, `status --porcelain`, `log -n`), with `GIT_OPTIONAL_LOCKS=0` / `--no-optional-locks` so a scan cannot take the index lock while another tool is working in the repo.
- A dirty or mid-edit repo is normal, not an error. Parsers must tolerate half-written files.
- Size caps per file; `content` stored in `context_items` is a snapshot with a hash, and `stale = 1` when the source changes or disappears.
- A scan failure is stored as a snapshot with `ok = 0` and an error; it never blocks the app.

### Cuentacolores adapter (verified against the real repo, read-only)

Location (decision 1, confirmed by the owner): Cuentacolores is `~/Estudio/proyectos/cocina-demo` (folder name is historical; `package.json` name is `mi-ciudad`; renamed to Cuentacolores in the repo's task T82; PixiJS 8.23 + Vite 8). `~/Sites/cuentacolores` is an older project and is not the active one: never register or scan it.

What exists there and how the adapter reads it:

| Need | Where | Parse |
|---|---|---|
| Project instructions | `CLAUDE.md`, `GEMINI.md`, `README.md`, `docs/{VISION,GDD,WORLD,ANIMATION,EPISODES,ORCHESTRA,STYLE}.md` | files as `context_items` (instruction/doc) |
| Outstanding tasks and missions | `tasks/QUEUE.md`, pipe table `id | estado | quien | que | depende`, states `todo/doing/done/blocked`, about 58 KB, edited by other agents | tolerant table parser; unknown rows go to `warnings`, never fail the scan |
| Current missions | `episodes/*/brief.md` + `ESTADO.md`; `art/briefs/<name>.json` with `<name>.state.json` from `tools/pipeline.mjs` | list as `missions` |
| Validation scripts | `package.json` scripts (`check` = `node tools/check.js`, `build`, `dev`, `preview`), plus `tools/check.js` | listed only, `read_only: unknown` until a human marks them; not executed in P1 |
| Git state | the repo (it currently has uncommitted changes and an active OpenCode session) | git section, dirty is informational |
| Recent reports | `docs/*.md`, `episodes/*/ESTADO.md` by mtime | `reports` |
| Screenshots and artifacts | image files in `art/`, newest N | referenced in place |
| Tools and capabilities | `tools/*.mjs|py`: asset pipeline, Hub image generation, asset review | `capabilities` (names only) |

Hard constraints from that project's own `CLAUDE.md`: never read or print the Hub token (it is used only via `tools/gen-images.mjs`); never overwrite approved assets; the owner pushes and deploys. Studio OS never modifies it, never runs `gen-images.mjs`, never pushes.

Future adapters (not in scope): `video` (project folder, EDL/render logs), `app` (generic package.json + git), reusing the `git` adapter as a base.

---

## 10. Frontend/backend contracts

Convention: new Tauri commands are `snake_case` with named arguments, return typed structs (`serde::Serialize`), and are mirrored in `types.ts`. Errors are `Result<_, String>` as today. Replace the `any` returns in `api.ts` as part of P0.

P1 commands: `register_project(name, department, project_type, workspace_path?)`, `scan_project(project_id)` (emits `project://scan`), `get_project_workspace(project_id)` (project, latest snapshot, context items, health, counts), `archive_project(id)`.
P2 commands: `create_brief`, `update_brief`, `decompose_brief(brief_id, tasks[])` (human or agent supplied list, creates tasks with criteria and dependencies in one transaction), `transition_task(id, to, reason?)`, `add_dependency`, `set_criteria`, `list_approvals`, `decide_approval(id, decision, comment)`.
P3 commands: `list_providers`, `set_provider_enabled`, `start_execution(task_id, agent_id, model_ref)`, `cancel_execution`, `retry_execution`, `get_execution(id)` (with events and usage).
P4: `run_validation(task_id)`, `request_review`, `regenerate(execution_id, note)`.

Compatibility: `bootstrap`, the legacy CRUD commands and the existing `lab_*` commands keep their names and shapes. `bootstrap` stops returning secrets (D5): `openai_api_key` is replaced by `openai_api_key_set: "1"|"0"`, and `SettingsView` is adjusted to match.

### Event contracts

Rule: persist first, then emit. The backend writes the state change and the `execution_events` row in a transaction, then emits. The webview is a viewer and never the writer of terminal state (fixes D3).

```
exec://event      { execution_id, task_id, project_id, seq, type, status, progress, at, payload }
                  type in: queued started progress tool_call tool_result model_call output usage error retry cancelled finished
project://scan    { project_id, state: started|finished|failed, snapshot_id?, error? }
approval://changed{ approval_id, subject_type, subject_id, status }
lab://update      unchanged
agent://run-update  kept until P3 replaces it, then removed (the only listener is in App.tsx:90)
```

`seq` is per execution and gap-free, so the UI can detect missed events and re-read from the DB. The frontend refetches the affected aggregate on `finished`/`approval://changed` instead of patching state by hand.

---

## 11. Security and permission model

Principles: Studio OS owns its own sandbox; project repos are read-only by default; humans approve anything that leaves the machine or touches a project.

Autonomy levels (existing 0 to 3) keep their meaning for the review gate, and gain hard limits that no level can raise:

| Level | Meaning | Hard limit at every level |
|---|---|---|
| L0 | Suggest only. Human approves BEFORE start and after | no write to a project repo |
| L1 | Runs, then waits for human approval (today's behaviour) | no commit, no push |
| L2 | Runs, auto-accepts non-deliverable output; deliverables still need approval | no spend on a non-enabled provider |
| L3 | Runs and accepts non-deliverable output without review | no deletion outside `<data_dir>/work` |

Permission profile per execution (`agent_runs.permission_profile`, default from `agents.permission_profile`):
- `read_only`: may read the adapter-approved project files; output goes to `<data_dir>/artifacts/...`.
- `sandbox_write`: works in `<data_dir>/work/<execution_id>/` (a copy or `git worktree`); the project repo is untouched; results captured as artifacts. This is the default for code-producing tasks.
- `workspace_write`: writes into the project repo. Disabled in the first release. Requires a per-project opt-in, a clean git state, and a human approval; never commits or pushes. Not available for Cuentacolores until the owner says so.

Other rules:
- Providers are `enabled = 0` until the user enables them. No execution starts on a disabled or `blocked` provider. The Lab's existing guards stay: never run a model recognised as paid, session cap of 60 remote runs, a non-zero reported cost blocks the model.
- The Lab runs OpenCode with `--auto` inside a throwaway fixture directory. Do not copy that flag into production runs against a real workspace until its exact semantics are confirmed and the run is confined to the sandbox directory. Not verified here.
- Secrets (decision 5, P0): credentials live in the macOS Keychain, accessed only from Rust (`secrets.rs`, `keyring` with the macOS native backend only). The WebView gets write-only commands (`set_secret(name, value)`, `delete_secret(name)`) and a status (`secret_status(name) -> set|unset`). No command ever returns a secret, and `bootstrap` never contains one. Provider HTTP calls and subprocess environments are built in Rust. Existing plaintext value in `settings.openai_api_key`: on first start, if non-empty, write it to the Keychain, read it back and compare, and only then blank the setting. If the Keychain write fails, leave the setting untouched and surface the error. The live key is currently empty. `providers.secret_ref` holds the Keychain item name only.
- CSP (P0): replace `csp: null` with an explicit policy. Starting point to test in `tauri dev` and in a release build: `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost`. `'unsafe-inline'` for styles is expected because the views use inline `style` props. Three.js may need `blob:` or `data:` for textures: loosen only what a failing load proves necessary. The updater runs in Rust, not in the WebView, so it is unaffected; verify anyway by opening Settings > About. Not verified in this pass.
- Tauri capabilities stay minimal. Do not add the `fs` or `shell` plugins; filesystem and subprocess access happen in Rust behind the path-confinement helper.
- Every state change and every approval is in `activity`, which is append-only by trigger.

---

## 12. Provider and usage strategy

Providers (from real integrations only; decision 7):

| Provider | Kind | Real today | Execution path |
|---|---|---|---|
| OpenCode free tier | `opencode_cli` | yes, via `exec_opencode` (82 benchmark runs) | the first and only execution backend: extract the engine to `exec/opencode.rs` and reuse it for tasks |
| Rayito (Ollama on the LAN) | `ollama` | yes, discovery and runs verified in the Lab | through OpenCode's config exactly as the Lab does |
| OpenAI-compatible endpoint | `openai_compat` | code exists in `agents.rs`, never run live | not an execution backend in this roadmap; left in place, not enabled, not extended |
| Simulation | `simulation` | labelled output only | DRY RUN, below |

DRY RUN (decision 4). The simulation provider is renamed in the UI and in stored data to "Dry run". Rules, enforced in Rust and, where possible, by the database (migration 0001 triggers `usage_no_dry_run`, `artifact_no_dry_run_deliverable`, `approval_no_dry_run`):
- Stored `mode = 'dry_run'` (legacy rows keep `simulated`; both are treated identically). Terminal status `dry_run`.
- It writes no tokens, no cost and no `usage_records`. The fabricated numbers it produced before (legacy runs in `agent_runs`) stay in the file untouched but are displayed as "simulated, not measured" and excluded from totals.
- It cannot create an approval, satisfy or pass an acceptance criterion, move a task to `review` or `done`, or create a deliverable artifact.
- Output is prefixed with a fixed banner and the UI shows a persistent DRY RUN badge on the run, the task and the Control Room row. It is never counted in "completed", never shown in the approvals queue.
- It is available only when the user enables it in Settings, labelled as a way to try the UI; it is not selectable by default and is never auto-chosen.
- The existing 3 `done` and 1 `awaiting_approval` simulated demo runs stay hidden as they are; do not edit or delete them.

Until real execution lands (P3), the planning and review lifecycle (P1, P2) works without any provider.

Provider registry: rows are created from discovery (`lab::discover`, `opencode models`) and manual entry, never seeded. `capabilities` JSON carries per-capability source labels (for example `tool_calling: {value, source}`), reusing the Lab probes.

Model selection: advisory only. Reuse `lab::intelligence()`, which already gives a per-task-category recommendation with evidence counts. Mapping from task `kind` to Lab category: `repository_understanding`, `debugging`, `reasoning`, `autonomous_tool_use` (scenarios A to D). The assignment dialog shows the recommendation with its evidence ("n runs, rounds, indicative or insufficient") and the human picks. No automatic switching. With the present data (round 2 incomplete, 0 human reviews, only two local models fully measured), the honest answer for most categories is "insufficient evidence"; the UI must say that.

Usage records: one row per model call (or one per execution when the provider only reports totals). Source labels are `measured`, `provider_reported`, `estimated`, `unavailable`, enforced by CHECK constraints (value present iff source is not `unavailable`). Rules:
- Latency measured by Studio OS is `measured`. Tokens from the provider's usage block are `provider_reported`. A flat per-token price is `estimated` and shown as such. The legacy 0.00001 per-token constant is removed from the live and dry-run paths: dry runs record no numbers at all, and a real run with no provider usage block records `unavailable`.
- Local inference cost is `unavailable` (electricity is not measured); free-tier cost is `unavailable` unless the provider reports it.
- Efficiency and quality-per-cost are derived views that appear only when both inputs exist; otherwise show `unavailable`.
- `usage_summary` is rebuilt as a union of `usage_records` (production) and `lab_runs` (benchmark), each section keeping its own source label. Lab data stays in `lab_runs`; it is not migrated.

Retry and recovery: a retry is a new execution linked by `parent_run_id`. Retry only on classified transient errors (the Lab's `is_retryable` rules: 429, rate limit, overloaded), maximum 1 automatic retry, then the human decides. Quota exhaustion (`provider.free-limit`) marks the provider `blocked` with the reason and never counts against the model. On startup, `running`/`queued` executions become `interrupted`, agents return to `idle`, and a pending approval is not created for them.

---

## 13. Implementation roadmap

| Phase | Outcome | Depends on |
|---|---|---|
| P0 Trust and reliability | Keychain credentials, CSP, honest real vs dry-run states, durable persistence independent of the window, real progress, honest usage labels, migration runner, CI, Vitest and Rust tests | none |
| P1 Project intelligence | register a project with a path, read-only git and Cuentacolores scan, context, health, workspace view, five-department naming | P0 |
| P2 Planning lifecycle | briefs, tasks with criteria and dependencies, approvals, persistent history; works with zero providers | P0, P1 |
| P3 OpenCode control plane | providers registry, observable OpenCode executions with events, usage, recovery, cancel, retry, model suggestion from the Lab | P2 |
| P4 Quality, artifacts, traceability | validation runs from allowlisted scripts, review gates, regeneration, artifacts and deliverable records, decisions, links, context | P3 |
| P5 3D connection | production data drives the existing studio; unified usage tab | P3 (P4 for approvals and decisions) |

The first milestone ("working production control plane") is P0 + P1 + P2 + P3. Brief items 1 to 5 and 11 are P1/P2; 6 to 10 need P3/P4. P1 and P2 deliver a usable planning and review tool before any provider runs.

---

## 14. 3D studio: real versus decorative

From `StudioView.tsx` and the `StudioSceneOptions`/`StudioSceneHandle` API (verified), plus `OVERNIGHT_REPORT.md` for the prop inventory (the individual props in `props.ts` were not each traced):

Real today: one character per agent row (colour and department from `agents`); the working state of an agent follows active runs (`setAgentWorking`); a department gets an activity glow when it has a project in `active` or `review`; clicking a room or agent opens a panel with that department's projects, agents and tasks.
Decorative today: desks, monitors with animated code, server racks, whiteboards, ambient particles, per-department props. Agents are seated at fixed desks; a desk is not a task.

Binding plan (P5,

| Production data | Visible representation | Scene API to add |
|---|---|---|
| Project in a department | a labelled board or pillar in the room, count of active projects | `setDepartmentState(deptId, { projects, blocked, awaitingApproval })` |
| Department | the five departments are the existing rooms; Media & Social and AI Lab stay as capability spaces (decision 3); labels updated, no layout change | none |
| Agent | existing character; add idle, working, waiting-for-approval and blocked poses | `setAgentState(id, state)` |
| Task assigned to an agent | a card or marker on that agent's desk, count badge | `setAgentTasks(id, n)` |
| Execution | the existing working animation plus the halo; failed runs shown | reuse `setAgentWorking` |
| Approval | a "review table" prop in a room (the AI Lab room is a candidate) with a pending count; click opens the approvals view | `setReviewQueue(n)` |

Implementation shape: `studio/bindings.ts` is a pure function from application data to a scene state object, unit-testable without WebGL. `StudioView` calls the handle with that object. Do not build a new environment in this mission.

---

## 15. Audit of previously planned work

| Item | Status | Notes |
|---|---|---|
| GitHub release | Done | v0.2.0 and v0.2.1 published with all four assets |
| Software updater | Configured, partially verified | pubkey in conf, signed artifacts and `latest.json` exist. In-app install from an older version not verified. macOS arm64 only. Repository must stay public |
| Settings tabs | Done | six tabs implemented, CHANGELOG 0.2.0. Defect D5 (key returned to webview) and D2 (usage mislabel) live here |
| Lab round 2 | Incomplete | only the two Rayito models; big-pickle blocked by quota; eight remote models have no round-2 data; 0 human reviews |
| Provider/model configuration | Partial | OpenAI-compatible settings exist but are unexercised; Lab model table is the only real model inventory; no provider registry |
| Application tests | Passing, narrow | 30 Rust tests pass (this pass), 3 ignored; no frontend tests; no PR CI; the schema and legacy CRUD have thin coverage |
| Docs | Stale | README outdated (D7); two historical reports |

Do not duplicate: the updater, the release workflow, the Settings tabs, the Lab (discovery, queue, scoring, intelligence), the measured/estimated vocabulary.

---

## 16. Decisions

Resolved on 2026-12-20 (section 0): Cuentacolores path; git left alone; departments and capability spaces; dry-run demotion; Vitest and Keychain approved; R3F not adopted; database untouched; OpenCode as first provider.

Still open, none blocks P0:
1. `workspace_write` for any project: not before the owner opts in per project.
2. Whether and when to clear the hidden demo rows: a future separate operation that must be reversible (for example export to a file, then flag) and explicitly approved. Not part of any task here.
3. Whether to keep `OpenAiCompatProvider` long term or remove it once OpenCode covers all needs.
4. Exact CSP once the real views exist (starting policy is in section 11).

---

## 17. Acceptance criteria and tests, by phase

General: `cargo test` passes (baseline 30 passed, 3 ignored), `npx tsc --noEmit` clean, `node scripts/check-version.mjs` OK, app starts against a copy of a real 0.2.1 database and against an empty one. New Rust tests go next to the code (`#[cfg(test)]`, in-memory SQLite, the house style). No test may call a real provider unless `#[ignore]`.

P0
- Migration runner applies 0001 once; second start is a no-op; a pre-migration backup file exists; fresh install and upgraded 0.2.1 database have the same `sqlite_master` objects.
- D1: a run that used the live provider is stored with `mode = 'live'`.
- D2: no cost computed from a flat rate is stored with `cost_measured = 1`; `usage_summary` source text is correct for estimated cost.
- D3: terminal run state is written by Rust before the event is emitted; on startup, leftover `running` rows become `interrupted` and agents become `idle` (test with a seeded DB).
- D5: `bootstrap` JSON contains no `openai_api_key`; Settings still lets the user save and shows "key set".
- D6: deleting a project with history is refused or archives it (test); `update_task` status goes through `transition_task`.
- `ci.yml` runs `cargo test`, `tsc --noEmit` and `vitest run` on push and pull request. Vitest is installed with at least one real test (the pure helper that maps run mode, status and measurement source to a label; it must show "DRY RUN" for `dry_run`/`simulated` and "estimated" for flat-rate cost).
- Secrets: no Tauri command or event payload contains a credential (test the `bootstrap` JSON and `secret_status`); the Keychain migration blanks the plaintext setting only after a verified read-back; a failed Keychain write leaves the setting intact.
- CSP: the app loads in `tauri dev` and in a release build with the policy set (3D scene renders, Settings > About checks for updates, no CSP violations in the console). Manual check, recorded in the task note.
- Dry run: a dry run writes no `usage_records`, no tokens, no cost, no approval, no deliverable, ends in status `dry_run`, never changes a task status and is excluded from completed counts and `usage_summary` totals (Rust tests plus the migration triggers).
- Real progress: progress text for a real run comes from provider or OpenCode events or measured elapsed time; no `sleep` that exists only to emit messages remains.

P1
- Registering a path that does not exist, is a file, or escapes via symlink is rejected (tests).
- Git adapter on a temp repo returns branch, head, dirty count and does not create `.git/index.lock` (test), and works on a non-git folder with `unavailable`.
- Cuentacolores adapter test uses a small fixture tree copied from the real layout (CLAUDE.md, a QUEUE.md with good and malformed rows, package.json scripts). It must never be pointed at the real repo in a test. Malformed rows land in `warnings`, the scan still succeeds.
- Manual check (not automated): register the real Cuentacolores path and confirm its files, git status and `git status` output are unchanged afterwards.
- Scan results appear in `ProjectWorkspaceView`; health is computed (open tasks, blocked, overdue milestones, pending approvals, repo dirty, last scan age), not stored.

P2
- Transition table tests cover every legal and illegal edge for brief, task, approval.
- Dependency cycle of any length is rejected; a task with an unfinished dependency cannot start.
- A task cannot become `done` with a `pending` criterion or `pending` approval.
- `decompose_brief` is atomic: on a bad dependency nothing is created.
- Every transition produces exactly one `activity` row; activity cannot be edited or deleted.
- With all providers disabled, the full path brief to tasks to review to approval to done works through the UI.

P3
- OpenCode is the only execution backend, and it is selectable only if
- Events have gap-free `seq`; killing the app mid-run leaves `interrupted`, not `running`.
- A usage row with a value and `unavailable` source cannot be written (DB CHECK, already verified on the migration).
- Cancel kills the subprocess within 2 seconds (the Lab already tests the queue; add one for production runs).
- Retry creates a child row
- The extraction from `lab.rs` changes no Lab behaviour: every existing `lab::` and `lab_scenarios::` test still passes unmodified.

P4
- Validation runs only scripts the adapter discovered and a human marked allowed; arbitrary commands are impossible from the UI.
- Rejection with a note creates a regeneration linked to the rejected execution; the original and its output remain.
- Deliverable records keep hash, size and the approval that accepted them.

P4 traceability and P5
- `bindings.ts` is a pure function with Vitest tests (approved) and no WebGL dependency.
- Scene API additions do not change the existing three handle methods.
