# Changelog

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
