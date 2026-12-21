-- 0001_production_core
--
-- STATUS: prepared, NOT applied by the app yet. db.rs has no migration runner today; the
-- runner is task P0-1 in docs/architecture/OPENCODE_HANDOFF.md. Until then this file is
-- inert. It was validated against a copy of a real 0.2.1 database (see the architecture
-- document, section 7).
--
-- Rules for this file:
--   * Runs exactly once, inside one transaction, recorded in schema_migrations by the runner.
--     It is NOT idempotent (ALTER TABLE ADD COLUMN); the runner is what guards re-runs.
--   * Additive only. No existing column, table or row is changed or dropped.
--   * Seeds nothing. Providers, agents and projects come from real discovery or the user.
--   * `agent_runs` is the execution table. It is extended, not duplicated.
--   * Status columns have no CHECK (house style, and a CHECK needs a table rebuild to change);
--     transitions are enforced in Rust. The measurement-source columns DO have CHECKs because
--     "measured vs estimated vs unavailable" is an invariant that must not depend on app code.
--   * Timestamps are local 'YYYY-MM-DD HH:MM:SS' text, same as the existing tables.

-- ---------------------------------------------------------------------------------------
-- New tables that existing tables will point at (must exist before the ALTERs below)
-- ---------------------------------------------------------------------------------------

CREATE TABLE briefs (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id),
    title       TEXT NOT NULL,
    body        TEXT NOT NULL DEFAULT '',          -- markdown
    goal        TEXT NOT NULL DEFAULT '',
    constraints TEXT NOT NULL DEFAULT '',
    status      TEXT NOT NULL DEFAULT 'draft',     -- draft | ready | decomposed | in_progress | delivered | archived
    idea_id     TEXT REFERENCES ideas(id),
    client_id   TEXT REFERENCES clients(id),
    created_by  TEXT NOT NULL DEFAULT 'human',     -- human | agent:<agent_id>
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX idx_briefs_project ON briefs(project_id, status);

CREATE TABLE providers (
    id            TEXT PRIMARY KEY,                -- stable slug: 'opencode-zen', 'rayito', 'openai-compat'
    kind          TEXT NOT NULL,                   -- opencode_cli | ollama | openai_compat | simulation
    name          TEXT NOT NULL,
    base_url      TEXT,
    locality      TEXT NOT NULL DEFAULT 'remote',  -- local | lan | remote
    enabled       INTEGER NOT NULL DEFAULT 0,      -- nothing executes until the user enables it
    secret_ref    TEXT,                            -- keychain item name; never the secret itself
    capabilities  TEXT NOT NULL DEFAULT '{}',      -- JSON, each value carries its own source label
    status        TEXT NOT NULL DEFAULT 'unknown', -- unknown | available | unavailable | blocked
    status_detail TEXT NOT NULL DEFAULT '',
    checked_at    TEXT,
    created_at    TEXT NOT NULL
);

-- ---------------------------------------------------------------------------------------
-- Extensions to existing tables (additive; REFERENCES columns default NULL as SQLite requires)
-- ---------------------------------------------------------------------------------------

ALTER TABLE projects ADD COLUMN project_type   TEXT NOT NULL DEFAULT 'general';   -- game | video | app | design | client | general
ALTER TABLE projects ADD COLUMN workspace_path TEXT;                              -- absolute path of the repo/folder, NULL if none
ALTER TABLE projects ADD COLUMN adapter_kind   TEXT NOT NULL DEFAULT 'none';      -- none | git | cuentacolores | ...
ALTER TABLE projects ADD COLUMN adapter_config TEXT NOT NULL DEFAULT '{}';        -- JSON, adapter-specific, no secrets
ALTER TABLE projects ADD COLUMN goal           TEXT NOT NULL DEFAULT '';
ALTER TABLE projects ADD COLUMN last_scan_at   TEXT;
ALTER TABLE projects ADD COLUMN archived_at    TEXT;                              -- archive instead of delete once history exists

ALTER TABLE tasks ADD COLUMN brief_id       TEXT REFERENCES briefs(id);
ALTER TABLE tasks ADD COLUMN kind           TEXT NOT NULL DEFAULT 'general';
ALTER TABLE tasks ADD COLUMN position       INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tasks ADD COLUMN blocked_reason TEXT;
ALTER TABLE tasks ADD COLUMN source         TEXT NOT NULL DEFAULT 'manual';       -- manual | brief | adapter
ALTER TABLE tasks ADD COLUMN external_ref   TEXT;                                 -- e.g. 'T93' from a project's own task list

ALTER TABLE agents ADD COLUMN enabled            INTEGER NOT NULL DEFAULT 1;
ALTER TABLE agents ADD COLUMN permission_profile TEXT NOT NULL DEFAULT 'read_only'; -- read_only | sandbox_write | workspace_write
ALTER TABLE agents ADD COLUMN capabilities       TEXT NOT NULL DEFAULT '[]';        -- JSON array of declared skills

-- agent_runs IS the execution table.
ALTER TABLE agent_runs ADD COLUMN kind              TEXT NOT NULL DEFAULT 'agent';  -- agent | validation
ALTER TABLE agent_runs ADD COLUMN attempt           INTEGER NOT NULL DEFAULT 1;
ALTER TABLE agent_runs ADD COLUMN parent_run_id     TEXT REFERENCES agent_runs(id); -- retry / regeneration chain
ALTER TABLE agent_runs ADD COLUMN provider_id       TEXT REFERENCES providers(id);
ALTER TABLE agent_runs ADD COLUMN model_ref         TEXT;                           -- 'provider/model' as in lab_models.id
ALTER TABLE agent_runs ADD COLUMN permission_profile TEXT NOT NULL DEFAULT 'read_only';
ALTER TABLE agent_runs ADD COLUMN work_dir          TEXT;                           -- sandbox dir the run executed in
ALTER TABLE agent_runs ADD COLUMN wall_ms           INTEGER;
ALTER TABLE agent_runs ADD COLUMN error             TEXT;
ALTER TABLE agent_runs ADD COLUMN cancel_requested  INTEGER NOT NULL DEFAULT 0;

-- ---------------------------------------------------------------------------------------
-- Production management
-- ---------------------------------------------------------------------------------------

CREATE TABLE acceptance_criteria (
    id          TEXT PRIMARY KEY,
    task_id     TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    position    INTEGER NOT NULL DEFAULT 0,
    text        TEXT NOT NULL,
    kind        TEXT NOT NULL DEFAULT 'manual',    -- manual | command
    check_spec  TEXT,                              -- JSON: for kind=command, the allowlisted script id from the adapter
    status      TEXT NOT NULL DEFAULT 'pending',   -- pending | passed | failed | waived
    last_result TEXT,                              -- JSON: evidence of the last check (exit code, output tail)
    checked_by  TEXT,                              -- 'human' | execution id of the validation run
    checked_at  TEXT
);
CREATE INDEX idx_criteria_task ON acceptance_criteria(task_id, position);

CREATE TABLE task_dependencies (
    task_id            TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    depends_on_task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, depends_on_task_id),
    CHECK (task_id <> depends_on_task_id)          -- longer cycles are rejected in Rust
);
CREATE INDEX idx_task_deps_reverse ON task_dependencies(depends_on_task_id);

CREATE TABLE milestones (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL REFERENCES projects(id),
    title        TEXT NOT NULL,
    due          TEXT,                             -- YYYY-MM-DD
    status       TEXT NOT NULL DEFAULT 'open',     -- open | done | dropped
    notes        TEXT NOT NULL DEFAULT '',
    source       TEXT NOT NULL DEFAULT 'manual',   -- manual | adapter
    external_ref TEXT,
    created_at   TEXT NOT NULL
);
CREATE INDEX idx_milestones_project ON milestones(project_id, status);

-- ---------------------------------------------------------------------------------------
-- Execution detail, usage, outputs
-- ---------------------------------------------------------------------------------------

CREATE TABLE execution_events (
    execution_id TEXT NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE,
    seq          INTEGER NOT NULL,                 -- 1.. per execution, assigned by the backend
    at           TEXT NOT NULL,
    type         TEXT NOT NULL,                    -- queued | started | progress | tool_call | tool_result | model_call | output | usage | error | retry | cancelled | finished
    payload      TEXT NOT NULL DEFAULT '{}',       -- JSON
    PRIMARY KEY (execution_id, seq)
) WITHOUT ROWID;

CREATE TABLE usage_records (
    id             TEXT PRIMARY KEY,
    execution_id   TEXT NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE,
    project_id     TEXT REFERENCES projects(id),
    task_id        TEXT REFERENCES tasks(id),
    provider_id    TEXT REFERENCES providers(id),
    model_ref      TEXT,
    recorded_at    TEXT NOT NULL,
    tokens_in      INTEGER,
    tokens_out     INTEGER,
    tokens_source  TEXT NOT NULL DEFAULT 'unavailable',
    cost_usd       REAL,
    cost_source    TEXT NOT NULL DEFAULT 'unavailable',
    latency_ms     INTEGER,
    latency_source TEXT NOT NULL DEFAULT 'unavailable',
    tool_calls     INTEGER,
    error          TEXT,
    -- Honesty invariant: a value exists if and only if its source is not 'unavailable'.
    CHECK (tokens_source  IN ('measured','provider_reported','estimated','unavailable')),
    CHECK (cost_source    IN ('measured','provider_reported','estimated','unavailable')),
    CHECK (latency_source IN ('measured','provider_reported','estimated','unavailable')),
    CHECK ((tokens_source  = 'unavailable') = (tokens_in IS NULL AND tokens_out IS NULL)),
    CHECK ((cost_source    = 'unavailable') = (cost_usd IS NULL)),
    CHECK ((latency_source = 'unavailable') = (latency_ms IS NULL))
);
CREATE INDEX idx_usage_exec    ON usage_records(execution_id);
CREATE INDEX idx_usage_project ON usage_records(project_id, recorded_at);
CREATE INDEX idx_usage_model   ON usage_records(model_ref, recorded_at);

CREATE TABLE artifacts (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL REFERENCES projects(id),
    task_id      TEXT REFERENCES tasks(id),
    execution_id TEXT REFERENCES agent_runs(id),
    kind         TEXT NOT NULL DEFAULT 'other',    -- text | code | report | image | video | audio | screenshot | build | other
    title        TEXT NOT NULL,
    storage      TEXT NOT NULL,                    -- studio (under the Studio OS data dir) | external (path in the project repo, read-only) | inline
    path         TEXT,                             -- relative to <data_dir>/artifacts/ when storage='studio'; absolute when 'external'
    inline_text  TEXT,                             -- only for small text, storage='inline'
    mime         TEXT,
    size_bytes   INTEGER,
    content_hash TEXT,                             -- sha256 of the bytes at capture time
    is_deliverable INTEGER NOT NULL DEFAULT 0,
    created_by   TEXT NOT NULL DEFAULT 'system',   -- human | agent:<id> | system | adapter
    created_at   TEXT NOT NULL
);
CREATE INDEX idx_artifacts_project ON artifacts(project_id, created_at);
CREATE INDEX idx_artifacts_task    ON artifacts(task_id);
CREATE INDEX idx_artifacts_exec    ON artifacts(execution_id);

-- ---------------------------------------------------------------------------------------
-- Quality and approval
-- ---------------------------------------------------------------------------------------

CREATE TABLE approvals (
    id           TEXT PRIMARY KEY,
    project_id   TEXT REFERENCES projects(id),
    subject_type TEXT NOT NULL,                    -- execution | task | artifact | brief | deliverable
    subject_id   TEXT NOT NULL,
    gate         TEXT NOT NULL,                    -- autonomy | output_review | deliverable | brief
    status       TEXT NOT NULL DEFAULT 'pending',  -- pending | approved | rejected | changes_requested | withdrawn
    requested_by TEXT NOT NULL DEFAULT 'system',
    requested_at TEXT NOT NULL,
    decided_by   TEXT,                             -- always 'human' for the first release
    decided_at   TEXT,
    comment      TEXT NOT NULL DEFAULT '',
    CHECK (subject_type IN ('execution','task','artifact','brief','deliverable'))
);
CREATE INDEX idx_approvals_pending ON approvals(status, requested_at);
CREATE INDEX idx_approvals_subject ON approvals(subject_type, subject_id);

-- ---------------------------------------------------------------------------------------
-- Context, knowledge, traceability
-- ---------------------------------------------------------------------------------------

CREATE TABLE context_items (
    id            TEXT PRIMARY KEY,
    project_id    TEXT REFERENCES projects(id),    -- NULL = studio-wide context
    kind          TEXT NOT NULL,                   -- instruction | doc | goal | reference | evidence | lesson | note
    title         TEXT NOT NULL,
    source_kind   TEXT NOT NULL DEFAULT 'manual',  -- manual | file | adapter | execution
    source_path   TEXT,                            -- absolute path for source_kind=file/adapter
    content       TEXT NOT NULL DEFAULT '',        -- snapshot, size-capped by the writer
    content_hash  TEXT,
    size_bytes    INTEGER,
    stale         INTEGER NOT NULL DEFAULT 0,      -- 1 when the source file changed or vanished since capture
    discovered_at TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);
CREATE UNIQUE INDEX idx_context_source ON context_items(IFNULL(project_id,''), source_path) WHERE source_path IS NOT NULL;
CREATE INDEX idx_context_project ON context_items(project_id, kind);

CREATE TABLE decisions (
    id             TEXT PRIMARY KEY,
    project_id     TEXT REFERENCES projects(id),   -- NULL = studio-wide
    title          TEXT NOT NULL,
    context        TEXT NOT NULL DEFAULT '',
    decision       TEXT NOT NULL,
    rationale      TEXT NOT NULL DEFAULT '',
    alternatives   TEXT NOT NULL DEFAULT '',
    status         TEXT NOT NULL DEFAULT 'accepted', -- proposed | accepted | rejected | superseded
    superseded_by  TEXT REFERENCES decisions(id),
    review_trigger TEXT NOT NULL DEFAULT '',
    decided_by     TEXT NOT NULL DEFAULT 'human',
    decided_at     TEXT NOT NULL
);
CREATE INDEX idx_decisions_project ON decisions(project_id, status);

-- Generic traceability edge: task -> decision, decision -> context_item (evidence), artifact -> execution ...
CREATE TABLE links (
    id         TEXT PRIMARY KEY,
    from_type  TEXT NOT NULL,
    from_id    TEXT NOT NULL,
    to_type    TEXT NOT NULL,
    to_id      TEXT NOT NULL,
    rel        TEXT NOT NULL,                      -- produced_by | evidences | decided_by | implements | supersedes | derived_from
    created_at TEXT NOT NULL,
    UNIQUE (from_type, from_id, to_type, to_id, rel)
);
CREATE INDEX idx_links_to ON links(to_type, to_id);

-- ---------------------------------------------------------------------------------------
-- Project intelligence: adapter scans and the audit trail
-- ---------------------------------------------------------------------------------------

CREATE TABLE project_snapshots (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL REFERENCES projects(id),
    adapter_kind TEXT NOT NULL,
    scanned_at   TEXT NOT NULL,
    ok           INTEGER NOT NULL,
    error        TEXT,
    git_head     TEXT,
    git_dirty    INTEGER,                          -- count of changed paths, NULL if not a git repo
    snapshot     TEXT NOT NULL DEFAULT '{}'        -- JSON: the adapter's read-only findings (see ProjectSnapshot contract)
);
CREATE INDEX idx_snapshots_project ON project_snapshots(project_id, scanned_at DESC);

-- Append-only audit trail for the whole production domain.
CREATE TABLE activity (
    id          TEXT PRIMARY KEY,
    project_id  TEXT REFERENCES projects(id),
    entity_type TEXT NOT NULL,                     -- project | brief | task | execution | approval | artifact | decision | provider | context
    entity_id   TEXT NOT NULL,
    action      TEXT NOT NULL,                     -- created | updated | status_changed | assigned | started | finished | approved | rejected | scanned ...
    actor       TEXT NOT NULL,                     -- human | agent:<id> | system | adapter:<kind>
    detail      TEXT NOT NULL DEFAULT '{}',        -- JSON: {from, to, reason, ...}
    at          TEXT NOT NULL
);
CREATE INDEX idx_activity_project ON activity(project_id, at);
CREATE INDEX idx_activity_entity  ON activity(entity_type, entity_id, at);
CREATE TRIGGER activity_no_update BEFORE UPDATE ON activity BEGIN SELECT RAISE(ABORT, 'activity is append-only'); END;
CREATE TRIGGER activity_no_delete BEFORE DELETE ON activity BEGIN SELECT RAISE(ABORT, 'activity is append-only'); END;

-- ---------------------------------------------------------------------------------------
-- Dry-run containment (product decision 2026-12-20): simulated / dry-run executions are never
-- real work. The database refuses to attach measurements, approvals or deliverables to them.
-- Legacy mode value 'simulated' and the new value 'dry_run' are both covered.
-- ---------------------------------------------------------------------------------------

CREATE TRIGGER usage_no_dry_run BEFORE INSERT ON usage_records
WHEN (SELECT mode FROM agent_runs WHERE id = NEW.execution_id) IN ('simulated','dry_run')
BEGIN SELECT RAISE(ABORT, 'dry-run executions cannot have usage records'); END;

CREATE TRIGGER artifact_no_dry_run_deliverable BEFORE INSERT ON artifacts
WHEN NEW.is_deliverable = 1 AND NEW.execution_id IS NOT NULL
 AND (SELECT mode FROM agent_runs WHERE id = NEW.execution_id) IN ('simulated','dry_run')
BEGIN SELECT RAISE(ABORT, 'dry-run output cannot be a deliverable'); END;

CREATE TRIGGER approval_no_dry_run BEFORE INSERT ON approvals
WHEN NEW.subject_type = 'execution'
 AND (SELECT mode FROM agent_runs WHERE id = NEW.subject_id) IN ('simulated','dry_run')
BEGIN SELECT RAISE(ABORT, 'dry-run executions cannot be submitted for approval'); END;
