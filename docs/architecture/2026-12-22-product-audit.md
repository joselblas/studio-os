# Studio OS product and architecture audit

Date: 2026-12-22. Read-only audit of branch `video-production` at 70202e9 (plus the other session's uncommitted work). Companion: `2026-12-22-p0-verification.md` (operational evidence).

Labels used in this document:
- Observed: read in code or queried in the live database.
- Recommendation: a proposal.
- Hypothesis: not checked.
- Status words: working (code and tests, not necessarily exercised on live data), unverified (code exists, never run end to end), partial, simulated (UI or fake data only), missing.

Live database facts (`~/Library/Application Support/studio-os/studio-os.db`, read with `immutable=1`): migration 6 of 8, 0 executions, 0 chat messages, no `memory/` folder, 94 approved and 76 pending knowledge items, 4 legacy `agent_runs` (all simulated), 65 capabilities at `available`, 2 at `installed`, none `tested` or `working`. The database reflects the last launched build, not the current code.

## A. Current reality

Working (code and unit tests):
- Discovery: `office.rs:discover`, `capabilities.rs`. Mac, Ollama on Rayito, OpenCode, Maxi and Hub, Claude Code, Codex and Vibe binaries and login status, remote providers declared in `~/.config/opencode/opencode.json` (the Tailscale Qwen server), Playwright, Criterio skills. Evidence levels recorded.
- Knowledge gate: only `review_status='approved'` reaches a model (`chat::build_pack`, `memory::collect_docs`).
- Playbooks: 8 in `exec.rs:PLAYBOOKS`, recorded lifecycle, validation (`quality.rs`), redaction, human review.
- Repository safety: repositories are never written; Pixel compares `git status` before and after.
- Video campaigns: `campaign.rs`, `video_tools.rs` (ffprobe inventory, ffmpeg QA, fact registry, publication blockers). Owned by the Video session.

Unverified:
- Claude Code, Codex, Vibe as executors (`office.rs:run_cli`). 0 executions in the live database.
- bagsearch memory (`memory.rs`). Binary and model exist, data folder never synced.
- Remote Qwen over Tailscale: probed, reachable only through OpenCode.

Partial:
- Project adapters (`adapters.rs`): Cuentacolores and a generic folder only.
- Browser: `playwright screenshot` plus curl (`exec.rs:inspect_core`). No sessions, forms or multi-step flows.
- Routing: keyword counts (`chat.rs:owner_department`, `classify_intent`) and a verb list (`exec.rs:work_intent`).
- AI Core: only the `contracts` crate is vendored (`Cargo.toml:30`).

Simulated:
- Legacy `agent_runs` and `SimulationProvider` (`agents.rs`, default `provider_mode = simulation`). Agents, Control Room and Tasks views use them. `WorkspaceView` reads `get_workspace_sessions` (`commands.rs:747`), which converts `agent_runs`, not `executions`.
- Characters change pose only; screens show no content.

Missing:
- Executors with tools or workspace access, session resume, cancel for executions, run queue or concurrency limit, any push, publish or release action, remote machine execution, multi-step plans from Nora, any App Factory playbook.

## B. What prevents replacing the fragmented workflow

1. Executors are text-only. `office.rs:82-84`: Claude Code `--tools ""` and `--no-session-persistence`; Codex `-s read-only --ephemeral`; Vibe `--approval-policy ask`; all in an empty temp folder.
2. "Continue working on Cuentacolores" maps to `game.hub_status` (`exec.rs:work_intent`), a status report.
3. No session id or resume. `exec.rs:recover` marks interrupted runs `failed`.
4. Chat does not use the executors: `chat.rs:run_chat` always calls `lab::exec_opencode_with`. `run_cli` is reached only from `exec.rs:call_model` and the allow test.
5. Five execution paths coexist: legacy `agent_runs`, `executions`, lab runs, chat, campaign phases.

## C. The twelve daily-workflow questions

| | Today | Gap |
|---|---|---|
| A. Discover resources | Automatic at start, light check every 5 min, full every 30 min | Not exercised on live data |
| B. Continue a project | Project found by name (`chat::resolve_project`), handed to a lead; playbook only on about 20 phrases | Continuation is a status report |
| C. Recover context | Approved knowledge, decisions and memory injected; project snapshot (`project_intel.rs`) | No "where we left off" pack from last executions, open tasks, repo state |
| D. Delegate to Claude Code, Codex, Vibe, OpenCode | Text answers; OpenCode as model runtime | No agentic run |
| E. Modify the right workspace | Read-only inspection of Cuentacolores | No isolated writable workspace (policy now approved, see below) |
| F. Browser automation | One-shot screenshots and page facts | No supervised sessions |
| G. Parallel tasks | A thread per `exec_start` | No queue, limits or cancel; one DB `Mutex` |
| H. Resume | No | See B3 |
| I. Review deliverables | Markdown deliverables, approve or reject | No diffs |
| J. Push, publish, release | By design no; approval only records a decision | No explicit-authorization action path |
| K. Multi-machine | Health probes, Ollama HTTP, Hub read through the project's own tool | No remote execution |
| L. No terminal windows | Text Q and A and 8 playbooks | Daily Claude Code work stays in terminals |

## D. Shared memory

Observed: the canonical store is SQLite (`context_items` approved, accepted `decisions`); a derived Markdown mirror lives under `<data dir>/memory/roots/` (one scope and one index per client). `memory::block` runs before each chat answer and each playbook, outside the DB lock, and injects cited passages `[M1]`. Executors receive passages in the prompt; they cannot query memory themselves (tools off). The bagsearch skill is installed for the user's own Claude Code sessions only. Not verified: sync, semantic health check, Spanish and English retrieval (see the verification report). Not present: write-back from executors, import of Claude Code session history, a contract by which an executor with tools can search the same memory.

## E. Nora and the specialists

Observed: intent is first-word and keyword based; the project is resolved by name; memory is retrieved; the lead is picked by `lead_of`; the executor is picked by `office::executor_choice` and `exec::choose_model`; work is delegated only as a playbook; steps are tracked in `executions.steps`; failures are recorded by `exec::fail` with no retry (chat tries up to three models); deliverables and human approval exist. Appearance versus reality: the office animation is driven by real events; the gap is that "delegation" means one of 8 fixed playbooks.

## F. Rooms

- Game Lab: Hub and repository status through the project's own tool (`game.hub_status`). Image generation stays in the Hub on Maxi. Do not rebuild it.
- Video Production: campaigns with ffprobe and ffmpeg QA, fact registry, publication gates. Editing is delegated to Productora (`~/Estudio/productora/trabajos`), which defines `video.ltx`, `video.bang`, `tts.*`, `mesh.*`, `image.*` but not `video.inventario`, `video.montaje`, `video.control`; the Edit phase is honestly "pending".
- Design and Research: Criterio skills parsed and applied as method by a model; `web.inspect`. No integration with the Criterio app itself.
- Client Services: Alejandro workspace from the Claude Projects folder, three playbooks, approved-only knowledge.
- App Factory: no playbook. Largest gap against the user's daily Claude Code use.
- Media and Social: `video.copy` only, from a campaign.

## G. Resource management

No capability graph. Registries: `EXECUTORS` const (`office.rs:39`), `capabilities` table, `lab_models`, `executor_allowed:*` settings, `resources.rs` live probes, `~/.config/opencode/opencode.json`, `~/Estudio/local.json`. The Resources view and the AI Lab Capabilities tab overlap.

## H. Duplication and risks

- AI Core already has the missing parts (`~/ai-core-os/rust/execution`: `CoreProviderAdapter` with detect, can_run, start, cancel; `CoreExecutionRequest` with `cwd`, `resumeSessionId`, `maxBudgetUsd`; an event stream; `approvals` policy engine). Studio OS vendors only `contracts` and reimplements lifecycle and approvals.
- Three registries instead of one graph.
- Keyword routing in three places (`chat.rs` DEPTS, `exec.rs` VERBS, `campaign::is_campaign_request`).
- Machine-specific values: `DEFAULT_RAYITO_URL` LAN IP, `~/Estudio/...` paths, Playwright under `/opt/homebrew/bin` (`capabilities.rs:146`).
- Legacy simulation is still the default provider and feeds the workspace viewer.
- Large files: `campaign.rs` 1,515 lines, `lab.rs` 1,505, `exec.rs` 1,212.
- Stale docs: README and the 2026-12-20 architecture note.

## I. Critical dependencies

1. Proof that one executor round-trips on live data.
2. Writable isolated workspaces. Decision approved 2026-12-22: Studio OS may create Git worktrees under its own data directory. Conditions: never write into original checkouts; never use Hireframe LIVE as a workspace; agents modify files only inside their worktree; diffs, test results and logs are captured; applying to an original repository, pushing, releasing and publishing each need separate explicit approval.
3. Cancel, resume, concurrency cap.
4. One session and event model read by the workspace viewer.
5. Intent detection that does not depend on keywords (hypothesis: small local classifier with keyword fallback).

## J. Roadmap

P0: verify existing executors, playbooks and memory on this machine; route chat through `executions`; cancel, concurrency cap and an `interrupted` state; make `WorkspaceView` read `executions`; demote `agent_runs`.
P1: agent session runner through AI Core's execution crate (Claude Code first, then OpenCode), worktree, resume, event stream, diff review; project continuation pack for Nora; one capability model replacing `EXECUTORS`; an App Factory playbook.
P2: briefs, tasks and dependencies (tables exist from migration 0001); remote execution on Rayito and Maxi; supervised Playwright flows; Productora job types; per-action approval for push and release.
P3: benchmark executors; cost-aware routing; characters walking, screens showing content.

## K. Acceptance criteria

1. Cold start: Resources lists every machine and executor with a level within a minute, no manual setup.
2. "Continue Cuentacolores" in Nora: names the project, last execution, open decisions, repo state, proposes the next action.
3. Delegate a small fix: the agent works in a worktree, Studio OS shows the diff, the original checkout is unchanged until applied.
4. Kill the app mid-run: relaunch shows the run as interrupted with a resume action.
5. Two tasks in different projects run in parallel and can be cancelled.
6. A Spanish question about an Alejandro document cites passages and shows nothing from other clients or from pending knowledge.
7. A site inspection with a form stops before submitting.
8. A push request produces a named approval; without a click nothing leaves the machine.

## L. Next three tasks

1. Verify existing executors and chat on this machine and record evidence (report: `2026-12-22-p0-verification.md`).
2. Agent session runner through AI Core, with worktree, resume and cancel.
3. Project continuation pack in Nora.
