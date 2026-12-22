# P0 operational verification

Date: 2026-12-22. Companion to `2026-12-22-product-audit.md`.

## Method

- Built the committed state of `video-production` (42e73a8) from a clean `git archive` copy in the session scratchpad with its own cargo target. The other session's working tree was not read, built or changed.
- Ran that build against a copy of the live data (`sqlite3 .backup` of the live database, read with `immutable=1`). The live database and the installed app (0.3.0) were not touched.
- A scratch-only driver (not in the repository) called the app's real command functions on the real `AppHandle`: `office_allow_executor`, `memory_sync`, `memory::search`, `exec_start`, `chat_send`. No UI was driven (computer use was held by another session).
- CLI-level checks used the same flags as `office.rs:run_cli`, in an empty folder.
- Capability levels below are those of the scratch copy. Nothing was promoted in the live database. To promote there, allow each executor in the app's readiness bar.

## Results

### Executors

| Executor | CLI level (same flags as the app) | In-app test (`office_allow_executor` then `run_cli`) | Level reached in scratch copy |
|---|---|---|---|
| Claude Code 2.1.353 | Answered OK. Reported 7,325 cache-creation and 76,918 cache-read input tokens for a one-word reply (about 0.037 USD) | Passed | tested |
| Codex CLI 0.178.0 | Answered OK (3,927 tokens) | Passed | tested |
| Mistral Vibe 3.2.7 | Answered OK. Warns `Settings for model 'zai-glm-5-3-flash-vibe-free' are ignored` | Passed | tested |
| OpenCode 2.6.1 | `lemonade/Qwen4-35B-A3B-Loom` OK in 7.6 s (one retry: "Busy with another request"); `opencode/big-pickle` OK in 2.9 s; `ollama/qwen2.5-coder:7b` OK in 15.3 s | Used by chat (below) | see defect D1 |

Not reached: `working` for any executor. That level needs use in an approved deliverable, which needs a human approval. None was given, so none was promoted.

### Playbooks (one per reachable room)

| Room | Playbook | Result |
|---|---|---|
| Game Lab | `game.hub_status`, auto model (chose `claude-code/default` by policy order) | Completed to `review_requested`, 189 s. Both Hub tool calls timed out; the deliverable said so and marked the facts `[TODO]`. Validation `warnings`. 87,841 tokens in, 469 out, measured |
| Game Lab | `game.hub_status`, forced `claude-code/default` | Completed in 10.9 s. Hub answered (queued 249, running 1, done 750; reviews pending 252, approved 322, rejected 426; worker Maxi paused, Rayito idle). Repository boundary check passed (`git status` identical before and after). Validation `ok`, 4 numbers flagged as unsupported (look like ids such as T01, likely false positives) |
| Design and Research | `web.inspect` on https://example.com | Completed. Two screenshots, page facts, rule-based observations, validation passed |
| Client Services | `clients.followups` on Alejandro | Not run. The router stopped and asked for approval of a remote model, because no local model reaches the bar and the material is client data. Correct by policy. Also Alejandro has 0 approved items, so there was nothing to analyse |
| Video Production | `video.creative_plan`, `video.copy` | Not run. They run from a campaign, which belongs to the other session's work |
| App Factory, Media and Social (own), AI Lab | no playbook | Missing |

### Chat

- "Pixel, let's continue working on Cuentacolores" from Reception started the same Hub status playbook (Pixel, Claude Code chosen by policy). Confirms that "continue" means a status check.
- "¿Qué reglas comunes tienen todos los juegos del estudio?" answered by Pixel with `rayito/qwen3:8b`, 3 memory passages cited as `[M1]`. The claims appear in the approved rules item.
- "What is the animation approach for the characters in Cuentacolores?" answered in Spanish with `rayito/qwen3:8b` and 3 passages, the top one `docs/ANIMATION.md`. A question in English got a Spanish answer, against the house rule "reply in the language of the request".

### Shared memory

- bagsearch 99 approved documents indexed, 1 scope (`studio`), first sync about 2 s, a later sync 0.5 s with 0 rewritten. Semantic search working, model hash check ok, search health check ok.
- English query "what is the animation style of the game characters" (Cuentacolores): top hit `docs/ANIMATION.md`.
- Spanish query "cómo es el estilo visual y la animación de los personajes": hybrid top hit "Estilo visual (v2...)", semantic top hit `docs/ANIMATION.md`.
- "common rules for all the games" and "reglas comunes de todos los juegos" (no project): both return "Reglas comunes a todos los juegos (1 a 26)" first. Cross-language retrieval works for this item.
- Client isolation: searches scoped to Alejandro return 0 hits for "animation style" and for pricing terms. Caveat: Alejandro has no approved items, so this shows pending knowledge is invisible, not that two populated client scopes are isolated. That second case is untested.

## Defects and findings (observed, none fixed)

- D1. `capabilities.rs:refresh_with` marks every capability not produced by its own `discover()` as `missing` unless the id starts with `exec:`, `provider:`, `machine:` or `memory:`. `tool:opencode:opencode` is written by `office.rs` and is therefore flipped to `missing: no longer found on this machine` while OpenCode works (CLI test and chat both ran through it). Because `promote` skips `missing`, OpenCode can never reach `working`. Fix: add `tool:opencode:` and `tool:hub:` to the exclusion list or let one module own them.
- D2. Claude Code with tools off still loads the user's global context. A one-word reply read about 84k input tokens; the Hub status runs read 88k and 93k. Cost and latency impact on every Claude Code call. Hypothesis: a minimal-context flag or isolated settings source would remove most of it; to be checked before the session runner is designed.
- D3. Hub tool timeouts on the first run were not retried, and the model was still called. The deliverable stayed honest, but a single retry of the tool step would have saved a 3-minute run.
- D4. The "unsupported numbers" check flags identifiers like `01`, `19`, `20`. Noise in validation.
- D5. English questions can get Spanish answers when sources are Spanish.
- D6. Live database is at migration 6 while the code is at 8. The installed app is 0.3.0. Memory and discovery only exist in current builds.

## Not verified

Remote execution on Maxi, Vibe or Codex running a playbook (only their test question), `design.skill_review`, `clients.*` with approved client knowledge, two populated client scopes, memory sync under concurrent writes, anything in the UI (animation, readiness bar, Work tab), the Video campaign flow, and the full `cargo test` suite (not run, to avoid load on the shared target).

## Capability changes

None applied to the live database. Scratch copy: three executors `tested`; no capability `working`.
