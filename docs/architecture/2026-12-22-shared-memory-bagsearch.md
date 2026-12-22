# Shared local memory (bagsearch)

2026-12-22. Status: implemented on `design/identity-v1`, not released.

## What is canonical
Studio OS already keeps approved knowledge (approved `context_items`, accepted `decisions`) and a person approves it. That stays the source of truth. The memory module writes a derived Markdown mirror of exactly that, and bagsearch indexes the mirror. Mirror and indexes live under `<data dir>/memory/` and can be deleted at any time; the next sync rebuilds both.

- `roots/studio/<project>/<kind>-<title>-<id>.md`: everything that belongs to no client.
- `roots/client-<client id>/...`: one folder and one SQLite index per client. A search chooses its scope from the project, never from the query text.
- Front matter on each file: `id, status: approved, type, project, project_id, source, origin, category, confidence, date, stale`. Filters such as `project_id=` and `type=` use it.
- Never written: pending, rejected or superseded items, proposed decisions, sample projects.

## Engine
bagsearch v0.1.2 (release binary, SHA-256 checked against `checksums.txt`) in `~/.local/bin`, model `granite-en-es` (31.5 MB, SHA-256 `1ec7d633...ab0ae`, pinned by bagsearch and checked again in the status panel) and llama.cpp b8121 CPU libraries in `~/.cache/bagsearch`. The vocabulary-trimming scripts were not run. The module never downloads: if the model or libraries are missing it indexes keywords only and says so.

## Flow
1. Search before work. `chat::run_chat` and `exec::run` call `memory::block` before the model runs, outside the database lock, for every executor alike (Claude Code, Codex, Vibe, OpenCode, Ollama, remote providers). The block goes first in the context, is labelled reference data, and passages are cited as [M1]. The execution log gets a "memory" step; chat stores the used passages in the route.
2. Sync is central. `memory::request_sync` coalesces requests; one writer at a time (bagsearch also takes a SQLite write lock). Triggers: startup (6 s after launch, never blocking), a 15 s fingerprint check of approved knowledge and accepted decisions, `knowledge_review`, and the "Refresh memory now" button. Search keeps working during a sync.
3. Health. After each sync a real search for a known document title must find that document. `semantic.working` is true only then; otherwise searches are forced to keyword mode and the panel says why.

Commands: `memory_status`, `memory_sync`, `memory_search(query, project_id?, agent?, mode?, filters?, limit?)`.

## Agent skills
The official bagsearch skill is installed unchanged in `~/.claude/skills/bagsearch/SKILL.md` (repository commit `6c28345`). It is for the person's own Claude Code sessions. Studio OS runs Claude Code, Codex and Vibe with tools off in an empty folder, so they cannot use a skill; they receive the retrieved passages instead. No skill was installed for Codex, Vibe or OpenCode: their skill formats were not verified, and the same two operations are served by the Studio OS adapter.

## Limits
- Ranking is the search engine's, not a guarantee: semantic search returns the nearest notes even when none answers the question.
- The mirror holds the text Studio OS captured, not the live source file. A changed source is flagged `stale`.
- Pending client documents are invisible to retrieval until a person approves them.
