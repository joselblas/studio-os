# The conductor and the shared core (0.7.0)

## Path of a message
1. `chat_send` asks `conductor::plan`, which calls `ai_core_routing::understand` with the names of projects and people.
2. Studio actions (task, project, client, event, idea, memory, mode) run at once in `conductor::apply`. Each returns how to undo it, stored in the message's `route.actions`.
3. Work becomes an `exec::Order`. A fixed playbook with real tools wins; otherwise `work.<room>` (any written piece) or `code.change`.
4. Messages about a campaign still go to `campaign::handle_chat` first, except creating, remembering and asking for the day.
5. Anything else is a question: `run_chat`, local models first (`chat_order`).

## Executions
- `exec::start(Order)` is the only way in. `plan.revises` links a new version to the one it changes; `plan.follows` links a retry.
- Stop: a `RunCtl` per run, visible to `run_cmd` through a thread local, so it reaches OpenCode, the CLIs and git.
- At most two runs with a model at once (`MAX_PARALLEL`).

## Boundaries
- Nothing is sent, published, committed, pushed or deleted from a sentence.
- `code.change` edits a clone in `<data>/workspaces/<id>` with its remote removed, hooks disabled and only Read, Edit, Write, Glob and Grep. `git status` of the original is compared before and after.
- Client material leaves this Mac only after a click for that run.

## Shared core
`ai-core-os` holds `rust/routing` and `packages/ui`. Next candidates, once the video work settles: the 3D stage (`src/studio/scene.ts`) and the executor policy (`office.rs`).
