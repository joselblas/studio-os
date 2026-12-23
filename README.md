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

- **My studio**: a conversation beside the live 3D floor. A sentence creates tasks, projects, clients,
  events, ideas and things to remember (each with an Undo), or starts work for a specialist in the
  background. The result comes back as a card: keep, change with a sentence, copy or discard.
- **Agenda**, **Rooms** (Game Lab, Video Production, App Factory, Design & Research, Media & Social),
  **Clients** and **AI Lab**. Rooms open on their own conversation; "Made here" keeps what they produced.
- **How a message is understood**: `ai-core-routing` (deterministic, no model) turns it into actions and
  `conductor.rs` carries them out. A question goes to `chat.rs`, which tries local models first.
- **Code changes**: `delegate.rs` clones the project's repository into the data folder, lets Claude Code
  edit that copy with file tools only, and returns a patch. The original is never written.
- **Knowledge import and review**: a project can point at a folder. Studio OS reads it without
  writing to it (text and Word files are read; PDFs and media are listed from file facts only),
  and every item arrives as pending with its source, date and a confidence you can correct.
  Only approved items reach chat. Conversation exports (ChatGPT, Claude) are not imported yet.
- **Capabilities** (AI Lab tab): what this machine can actually use, with levels
  missing, installed, available, tested, working. Criterio skills are guidance text handed to a
  model when a request clearly matches; browser automation (Playwright) can be tested on demand.
  Nothing runs without a person approving external messages, publishing, commit or push,
  destructive changes or spending.
- **Work (specialist executions)**: in Game Lab, Client Services, Design & Research and Media,
  "Made here" starts a playbook. Each run records request, context, specialist, provider,
  tools, execution, deliverable, validation and review, and stops for your approve or reject.
  Real playbooks: Pixel reads the Cuentacolores Hub queue and workers through the project's own
  tool and checks the repository did not change; Leo analyses, drafts and plans follow-ups from
  approved client knowledge only; Vera applies a Criterio skill (parsed into its steps, rules and
  output format) and can inspect a URL with Playwright, with desktop and mobile screenshots.
  Model choice is by task: a weak local model is not used for hard work, and a stronger remote
  free model is offered with its reason and needs your click. Client work defaults to local.
- **Machines and helpers** (AI Lab tab): machines probed now (Rayito, Maxi), providers, agents, running work,
  tools and workload. Nothing is simulated.
- **Knowledge sources**: folders (text, Word, PDF text through PDFKit), and ChatGPT or Claude
  `conversations.json` exports (or their zip). Everything arrives pending review.
- **Projects with an adapter**: Cuentacolores is read from `~/Estudio/proyectos/cocina-demo`
  (read-only: Studio OS never writes, commits or pushes there). Its state, queue, visual
  production, development facts and knowledge are shown with the project's own claims kept
  separate from anything Studio OS verified.
- **AI Lab**: model registry, benchmarks, and a Routing tab (providers, policy, measured usage,
  routing history). Rooms use these services; nothing is configured per room.
- **Agents and runs**: autonomy levels L0 to L3. Without a live provider a run is a clearly
  labelled DRY RUN: no model is called, and no tokens or cost are recorded. Live runs record
  only what the provider reports. Cost is never computed from a flat rate.

A fresh install starts empty apart from the studio's named agents. No projects or clients are seeded.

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
- Shared with other apps through `ai-core-os`, copied and pinned by `scripts/sync-ai-core.mjs`:
  the crates in `src-tauri/vendor/ai-core` and the interface in `src/vendor/ai-core-ui`. Do not edit the
  copies; change them in `ai-core-os`, commit there and sync.
- Frontend in `src/`: views in `src/views/`, components in `src/components/`, the Three.js
  stage in `src/studio/`, label helpers in `src/lib/honesty.ts`.
- Events: `agent://run-update` for runs and `chat://update` for chat answers. Rust writes the
  terminal state before emitting; the frontend only displays and refetches.

Design notes: `docs/design/`. Architecture and handoff: `docs/architecture/`.

## Install and upgrade
macOS on Apple silicon only. Download the `.dmg` from the GitHub Release and drag Studio OS to Applications. An installed 0.2.x or 0.3.x updates in place from Settings > About (signature-checked). On first start 0.4.0 migrates the database and saves `studio-os.db.bak-before-NNNN` beside it.

## Known limitations
- Claude Code, Codex and Mistral Vibe run recorded work only after you allow each one; allowing runs one real test question. They use your own accounts. Their order in routing is a policy, not a benchmark.
- Chat starts recorded work from clear requests ("continue with Cuentacolores" in the project's room). Pixel's only open playbook is the Hub and repository status check; he does not detect missing assets. Playwright inspects URLs only.
- Characters change pose with real events; they do not walk between rooms.
- Conversation importers were tested with synthetic exports. Local models are weak; every deliverable needs your review.

## Releases and updates

In-app updates (Settings > About) are verified with a signing key. See `docs/RELEASING.md` and
`CHANGELOG.md`.
