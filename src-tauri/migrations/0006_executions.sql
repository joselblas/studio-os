-- 0006: specialist executions. One row per piece of delegated work, with its lifecycle.
CREATE TABLE executions (
    id            TEXT PRIMARY KEY,
    project_id    TEXT,
    department    TEXT NOT NULL,
    agent_id      TEXT,
    agent_name    TEXT,
    playbook      TEXT NOT NULL,
    title         TEXT NOT NULL,
    request       TEXT NOT NULL DEFAULT '',
    state         TEXT NOT NULL,              -- received, running, review_requested, approved, rejected, failed
    steps         TEXT NOT NULL DEFAULT '[]', -- lifecycle log: [{stage,status,detail,at}]
    plan          TEXT NOT NULL DEFAULT '{}', -- provider, model, tools and the reasons
    deliverable   TEXT NOT NULL DEFAULT '',
    evidence      TEXT NOT NULL DEFAULT '[]', -- raw tool output, screenshots, sources
    validation    TEXT NOT NULL DEFAULT '{}',
    review_status TEXT NOT NULL DEFAULT 'none' CHECK (review_status IN ('none','requested','approved','rejected')),
    review_note   TEXT,
    reviewed_at   TEXT,
    model_ref     TEXT,
    tokens_in     INTEGER,
    tokens_out    INTEGER,
    cost          REAL,
    usage_source  TEXT NOT NULL DEFAULT 'unavailable',
    wall_ms       INTEGER,
    error         TEXT,
    created_at    TEXT NOT NULL,
    started_at    TEXT,
    finished_at   TEXT
);
CREATE INDEX idx_exec_project ON executions(project_id, created_at);
CREATE INDEX idx_exec_dept ON executions(department, created_at);
