-- 0005: what the studio can actually do, with an honest level for each capability.
-- installed: found on disk. available: a check ran now and succeeded. tested: a functional
-- test succeeded and was recorded. working: used successfully in real work.
CREATE TABLE capabilities (
    id           TEXT PRIMARY KEY,              -- kind:source:name
    kind         TEXT NOT NULL,                 -- skill | tool | app | provider
    name         TEXT NOT NULL,
    source       TEXT NOT NULL,                 -- criterio | playwright | opencode | hub | ...
    department   TEXT,                          -- room it mainly serves, NULL = studio-wide
    description  TEXT NOT NULL DEFAULT '',
    path         TEXT,                          -- absolute path of the file or binary
    level        TEXT NOT NULL DEFAULT 'installed' CHECK (level IN ('installed','available','tested','working','missing')),
    evidence     TEXT NOT NULL DEFAULT '',
    checked_at   TEXT,
    tested_at    TEXT,
    test_result  TEXT,
    requires_approval TEXT NOT NULL DEFAULT '[]' -- JSON list of action classes that always need a human yes
);
CREATE INDEX idx_capabilities_kind ON capabilities(kind, department);
