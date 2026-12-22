-- 0007: the office adds one capability level, "authenticated" (login verified, not yet allowed for work),
-- and executor/provider rows. SQLite cannot alter a CHECK, so the table is rebuilt with the same columns.
-- The table is derived data (rediscovered at every start); test records are copied across.
CREATE TABLE capabilities_new (
    id           TEXT PRIMARY KEY,
    kind         TEXT NOT NULL,                 -- skill | tool | app | provider | executor
    name         TEXT NOT NULL,
    source       TEXT NOT NULL,
    department   TEXT,
    description  TEXT NOT NULL DEFAULT '',
    path         TEXT,
    level        TEXT NOT NULL DEFAULT 'installed' CHECK (level IN ('installed','authenticated','available','tested','working','missing')),
    evidence     TEXT NOT NULL DEFAULT '',
    checked_at   TEXT,
    tested_at    TEXT,
    test_result  TEXT,
    requires_approval TEXT NOT NULL DEFAULT '[]'
);
INSERT INTO capabilities_new SELECT id, kind, name, source, department, description, path, level, evidence, checked_at, tested_at, test_result, requires_approval FROM capabilities;
DROP TABLE capabilities;
ALTER TABLE capabilities_new RENAME TO capabilities;
CREATE INDEX idx_capabilities_kind ON capabilities(kind, department);
