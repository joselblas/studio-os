# Agent Workspace Contract

Version: **1.0.0**

A framework-independent, versioned contract for the Agent Workspace capability — the shared visual and functional environment where users interact with agents, follow their work, inspect outputs, read documents, browse websites, and continue working with results.

## Design Principles

1. **Survives technology migration** — The contract is defined as JSON Schema and generates types for TypeScript, Rust, and any other language. Criterio's planned Electron→Rust migration will consume the same contract without changes.
2. **Separates concerns** — Contract (data model) ≠ Runtime (browser/persistence/agent adapters) ≠ Presentation (UI components).
3. **No sensitive data** — Credentials, cookies, session tokens, and private environment information are explicitly excluded.
4. **Stable identifiers** — All entities have stable IDs addressable independent of the displaying component.
5. **Real data only** — The contract describes real agent activity. Host applications must not fabricate events or outputs.

## Architecture Layers

```
┌─────────────────────────────────────────────────────┐
│              PRESENTATION LAYER                     │
│  React/TS · Vanilla JS · Rust/GPU · etc.           │
│  Workspace shell · Sidebar · Viewer · Browser UI    │
└─────────────────────────────────────────────────────┘
                        │ consumes contract types
┌─────────────────────────────────────────────────────┐
│              RUNTIME ADAPTER LAYER                  │
│  Tauri commands · Electron IPC · Python HTTP       │
│  Browser adapter · Persistence · Agent execution    │
└─────────────────────────────────────────────────────┘
                        │ produces/consumes contract JSON
┌─────────────────────────────────────────────────────┐
│              CONTRACT LAYER                         │
│  agent-workspace.schema.json (this directory)      │
│  Generated: TypeScript · Rust · (other languages)   │
└─────────────────────────────────────────────────────┘
```

## Files

| File | Purpose |
|------|---------|
| `agent-workspace.schema.json` | Canonical JSON Schema (language-neutral) |
| `agent-workspace.ts` | Generated TypeScript types |
| `agent-workspace.rs` | Generated Rust types (serde) |

## Core Entities

### AgentSession
The root entity. Represents a complete agent interaction with:
- `agent` — Agent identity (id, name, role, color)
- `task` — The task being worked on
- `status` — Current execution status
- `timeline` — Chronological events (started, tool calls, artifacts, approvals, errors)
- `artifacts` — Generated outputs with provenance
- `browser_sessions` — Browser sessions opened during the task
- `approval_requests` — Pending and historical approval requests
- `summary` — AI-generated or human-written summary
- `recovery` — Resume state for interrupted sessions

### TimelineEvent
A single event in the agent's activity history. Types include:
- `task_started`, `task_completed`, `task_failed`, `task_interrupted`
- `tool_called`, `tool_result`
- `artifact_created`, `artifact_updated`
- `browser_opened`, `browser_navigated`, `page_extracted`
- `approval_requested`, `approval_granted`, `approval_denied`
- `error`, `recovery_attempt`, `milestone`

### Artifact
A generated output with:
- `kind` — markdown, text, html, pdf, image, code, diff, json, csv, etc.
- `title`, `description`
- `source` — Provenance (agent_output, file, browser_capture, etc.)
- `content_ref` — How to retrieve content (inline, file_path, blob_url, data_url)

### BrowserState
Browser session state:
- `session_id`, `url`, `title`, `loading`
- `can_go_back`, `can_go_forward`
- `isolation` — ephemeral, user-authorized, or none
- `agent_id`, `task_id` — Ownership

### ApprovalRequest
Pending user approval for sensitive actions:
- `action` — What requires approval (submit_form, send_email, etc.)
- `status` — pending, granted, denied, expired
- `risk_level` — low, medium, high, critical

## Usage by Product

### Studio OS (Tauri 2 + React + Rust) — Reference Implementation

**Runtime adapter** (`src-tauri/src/workspace.rs`):
- Converts `AgentRun` + `Task` + `Agent` models → `AgentSession`
- Exposes `get_workspace_sessions` Tauri command

**Presentation** (`src/views/WorkspaceView.tsx`):
- React component consuming contract TypeScript types
- Sidebar with session list, main output viewer, timeline, artifacts tabs
- Resizable/collapsible layout

### Criterio (Electron/React → planned Rust migration)

**Current state**: Has its own `src/shared/workspace/types.ts` with similar concepts.

**Migration path**:
1. Replace local types with generated types from `agent-workspace.ts` (TypeScript) or `agent-workspace.rs` (Rust)
2. The Electron `WebContentsView` browser adapter maps to the contract's `BrowserState`
3. Future Rust migration consumes the same `agent-workspace.rs` types natively

**No changes required to user-visible behavior** — the contract defines data structure, not UI implementation.

### Hireframe (Tauri 2 + Vanilla JS + Python)

**Current state**: Has `app/workspace-surface.js` with similar overlay concept.

**Integration path**:
1. Python backend produces JSON matching the contract schema
2. Vanilla JS consumes the JSON (types are documentation, runtime uses plain objects)
3. Existing Playwright browser runtime maps to contract `BrowserState`

## Versioning & Compatibility

- **Major version** (`1.x.x`): Breaking changes. Old clients must be updated.
- **Minor version** (`x.1.x`): Backward-compatible additions. Old clients ignore new fields.
- **Patch version** (`x.x.1`): Bug fixes, no structural changes.

When adding fields, always make them optional (`Option<T>` in Rust, `?` in TypeScript) to maintain backward compatibility.

## Security

The contract explicitly excludes:
- Passwords, cookies, session tokens
- API keys and credentials
- Private environment variables
- Full browser page content (only extracted text via `ExtractedPage`)

Runtime adapters are responsible for enforcing these boundaries.

## Testing

Rust tests in `agent-workspace.rs` verify:
- Serialization/deserialization round-trips
- Enum variant naming matches schema
- Optional field handling
- Full session construction

Run with: `cargo test` in `src-tauri/`
