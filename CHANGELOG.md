# Changelog

## 0.7.0

Ask, and the studio does it. The home screen is now a conversation beside the live studio floor, and the forms are gone.

### Ask for things
- Say it in Spanish or English and it is done: tasks, projects, clients, agenda, reminders, ideas, things to remember. Each one has an Undo beside it.
- Several things in one message ("create this, and then write that") are split and done together.
- Any other work ("write three posts", "prepare a proposal") goes to the right person in the background. You can keep asking meanwhile. Call someone by name and they do it.
- Results come back in the conversation. Keep it, change it with a sentence ("shorter, in Spanish"), copy it or discard it. Every version is kept.
- Stop work at any time and try again after a failure. Two jobs run at once; the rest wait their turn.
- A macOS notice tells you when work is ready and you are in another app.

### Code
- "Fix ... in Hireframe": Claude Code changes a private copy of the repository and brings back the diff. Your repository is never written, nothing is committed or pushed, and no command is run. It needs your permission once, and a yes each time for client code.

### The studio
- New menu: My studio, Agenda, Rooms, Clients, AI Lab. The next event, the theme switch and new versions sit at the bottom.
- The floor is on the home screen. The camera goes to whoever is working and their bubble says which step they are on. It draws less when nothing happens.
- Dark theme.
- Agenda with your tasks beside the month. Projects, tasks and clients are edited by clicking the text.
- Rooms open on the conversation, with fewer tabs. The rest is under More.
- Settings > About shows the notes of a new version properly.

### Models
- Client work stays on this Mac without asking when a local model is good enough.
- If no local model answers in the chat, an account you have already allowed can answer. Never for client material and never in Economy.

### Fixed
- Editing a project, task, client or idea did not save anything. It does now.
- Creating a task from its form, giving a task to an agent and changing an agent's level failed silently.
- A character could stay busy after its work had ended.
- "guion" was sent to Design because it contains "ui". Short keywords now need the whole word.

### Known limits
- Specialists write from what the studio knows and what you give them. They cannot browse the web.
- Code changes are not tested: run your tests after applying the patch.
- With small local models, check the result before using it.

## 0.6.0

- Campaign autopilot: a campaign now runs every phase that needs no decision by itself (inventory, creative plan, assembly, technical QA, captions) and stops only to ask you to confirm the plan, review the videos, approve captions and upload to Meta. It resumes after a restart and reuses finished work.
- Editing no longer waits for Productora: Studio OS assembles each piece with ffmpeg (short real segments, 4x5, silent audio track) into its own folder. The selection is mechanical, nobody has watched the clips, so the visual review decides.
- Studio floor: campaign agents leave their desks, walk, work standing up and carry a label with what they are doing, from real phase state.

## 0.5.0

- Shared memory for every specialist, built on bagsearch with the trimmed English and Spanish Granite model. Approved knowledge and accepted decisions are mirrored as Markdown (one scope per client, one index per scope) and searched by keyword, meaning or both before each chat answer and each specialist task, whichever executor runs. Sync is central, incremental and never blocks startup. Memory status appears in Resources and AI Lab. See docs/architecture/2026-12-22-shared-memory-bagsearch.md.

- Campaigns redesigned as a production floor: real agents (Dante, Reel, Coco) at stations driven by real phase state, expandable pipeline, piece cards with in-app playback and version comparison, activity feed from recorded events, native folder picker with remembered folders, several folders per campaign, Reception can start and control campaigns without duplicates. New dependency: tauri-plugin-dialog (dialog:allow-open only). Video playback uses the asset protocol, scoped per file to the piece being viewed.


- Video campaigns: six phases with gates, pause and resume, retries that keep earlier attempts, three tables (migration 0008). Technical inventory and QA with ffprobe and ffmpeg, fact registry, per-publication approvals, guided Meta checklist, natural-language revision of one piece, Reception intent, Campaigns tab in Video Production. Editing waits for Productora job types (contract in docs/architecture). See docs/architecture/2026-12-22-video-campaigns.md.

## 0.4.0

The office starts itself. On launch Nora wakes the studio and the team checks what this Mac and the network actually offer, in the background, without slowing the app down.

New
- Automatic discovery: this Mac, Ollama on Rayito, OpenCode, Maxi and the Cuentacolores Hub, Claude Code, Codex CLI, Mistral Vibe, remote model servers declared in your OpenCode configuration (found on Tailscale, probed and tested with a real question), Playwright and the Criterio skills. Results are cached; a light health check runs every 5 minutes and a full one every 30.
- Honest levels: installed, authenticated, available, tested, working. Nothing is promoted without a recorded check.
- Readiness bar with three states: discovering, ready, action required. Optional decisions (allowing a billed executor) appear as one button each. Details and a re-check are one click away.
- Executors: Claude Code, Codex and Mistral Vibe can run work with tools off in an empty scratch folder. They are never used until you allow each one; allowing runs one test question. Client material always asks first. Tokens are stored only when the CLI reports them.
- Routing modes Turbo, Economy and Quality. Auto stays the default. The explanation says when an executor was chosen by policy order because it has no benchmark yet.
- Animated office driven by real events: characters sleep, wake, inspect, think, work, review, ask for approval, show failure. Specialists with a deliverable waiting for you stay in the asking pose.
- Chat can start work: a clear request such as "continue working on Cuentacolores" in the right room starts the same recorded execution as the Work tab. Anything unclear stays a normal chat answer.
- Resources dashboard: machines now include the Tailscale server behind a declared remote provider, with last check; a new Executors table shows level, last test, runs in recorded work, measured tokens and what each can run.
- Nora greets with the studio's readiness. When a person has already allowed an executor and no local model reaches the bar for a non-client task, the allowed executor is used without a second question (never for client material, never in Economy). The model list offers allowed executors and tested remote providers for recorded work only, as a manual override.
- "working" now means used in an approved deliverable, not just a produced one.
- Migration 7 adds the "authenticated" level to the capabilities table (rebuilt; it is rediscovered at every start).

Known limitations
- Claude Code, Codex and Mistral Vibe were verified up to their login status here. Their test question runs only after you allow them, so they have not been exercised end to end yet.
- Executors have no benchmark. Their order is a policy (Claude Code, Codex, Vibe, remote model), not a measurement.
- Characters change pose and halo with real events but do not walk between rooms. Screens brighten with activity; they do not show content.
- Pixel's only real playbook is the Hub and repository status check. Chat starts it, but it is not yet an open-ended "continue production" agent.
- Hub, Criterio and browser automation are discovered; Criterio skills run as guidance, Playwright inspects URLs only.

## 0.3.0

Studio OS moves from a project manager with a 3D floor to a studio where named leads route work, work is delegated with a recorded lifecycle, and everything a deliverable draws on is reviewed first.

New
- Reception and leads: Studio opens on Nora, who finds the project or client you name and hands the question to the room lead (Pixel, Vera, Atlas, Dante, Ada, Leo, Coco). Existing agents keep their ids; Pixel, Vera and Atlas were re-homed as leads and Nora, Dante, Ada, Leo and Coco were added.
- Work tab (Game Lab, Client Services, Design & Research, Media): playbooks that run real tools and a model, record every step (request, context, specialist, provider, tools, execution, deliverable, validation, review), and stop for your approve or reject. Nothing is sent, published, committed or written to a repository.
  - Pixel reads the Cuentacolores Hub queue and workers through the project's own tool and checks that the repository did not change.
  - Leo analyses reports, drafts proposals and lists follow-ups from approved client knowledge only.
  - Vera applies a Criterio skill (parsed into purpose, steps, rules and output format) and can inspect a URL with Playwright, with desktop and mobile screenshots.
- Knowledge review: folder imports (text, Word, PDF text through PDFKit) and ChatGPT or Claude conversation exports arrive pending. Only approved items reach chat or a playbook.
- Alejandro: a client workspace is created from the Claude Projects folder. No commercial terms, contacts or prices are recorded.
- Model routing by task: a minimum benchmark per complexity, latency and context size. A stronger remote free model is offered with its reason and needs your click. Client work defaults to local.
- Output checks: emoji and em dashes removed, truncated answers flagged, sections and numbers not found in the sources flagged.
- Resources tab: machines probed now (Rayito, Maxi), providers, agents, running work, tools, workload.
- Capabilities tab (AI Lab): what this Mac can actually use, with levels missing, installed, available, tested, working.
- AI Lab Routing tab. The studio stage shows a reception desk, lead nameplates and who is working.

Changed
- The OpenAI key lives in the macOS Keychain. A strict Content Security Policy is set.
- Runs are labelled honestly: dry runs record no tokens or cost; tokens are stored only when the provider reports them.
- GUI launches get the usual tool folders on PATH, so opencode, node and Playwright are found when the app starts from Finder.

Upgrading from 0.2.1
- Six database migrations run once on first start. A copy of the database is saved next to it as `studio-os.db.bak-before-NNNN` before each step. Existing agents, projects, clients, tasks and AI Lab data keep their ids.

Known limitations
- Claude, Codex and Mistral Vibe CLIs are detected and listed, but they are not executors yet.
- Pixel does not detect missing assets or build visual review manifests; the project's check tool writes into the repository, which Studio OS does not do.
- Playwright is used for URL inspection only. Form preparation and multi-step flows are not built.
- Playbooks start from the Work tab, not from chat.
- The conversation importers were tested with synthetic exports only.
- Local 7B and 8B models follow instructions poorly. The checks catch some, not all, errors; deliverables need a human review.
- Only macOS on Apple silicon is built.

## 0.2.1

- Fixed: the sidebar footer showed a hardcoded v0.1.0. It now shows the real app version, the same one as Settings > About.

## 0.2.0

- Settings rebuilt as six tabs: General, AI Providers & Models, Agents & Automation, Usage & Consumption, Workspace & Data, About. Every control is wired to the backend and persisted.
- In-app updates: check, download with progress, signature-verified install and restart, from GitHub Releases (Tauri updater).
- AI Lab: Model Intelligence computed from stored benchmark runs (per-task recommendation, completion rate, tool reliability, evidence quality, cost provenance) and Round 1 vs Round 2 comparison.
- Demo content removed from the normal experience. A fresh install starts empty; rows from earlier versions are hidden, not deleted.
- Fixed: "Clear samples" deleted every agent run, and "Reset to samples" wiped all data. The reset is gone and clearing only removes rows flagged as demo content.

## 0.1.0

- First working desktop app: 3D studio, agents, projects, tasks, SQLite persistence.