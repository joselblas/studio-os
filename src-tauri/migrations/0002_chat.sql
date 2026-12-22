-- 0002_chat
--
-- Department chat. One persistent thread per (department, project). Messages carry the
-- routing decision (JSON) so every answer can be audited: who was asked, with what context,
-- on which model, and what was measured. Additive only.

CREATE TABLE chat_threads (
    id          TEXT PRIMARY KEY,
    department  TEXT NOT NULL,                      -- one of the seven room ids
    project_id  TEXT REFERENCES projects(id),       -- NULL = room-level conversation
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE UNIQUE INDEX idx_chat_thread_scope ON chat_threads(department, IFNULL(project_id, ''));

CREATE TABLE chat_messages (
    id           TEXT PRIMARY KEY,
    thread_id    TEXT NOT NULL REFERENCES chat_threads(id),
    role         TEXT NOT NULL,                     -- user | assistant | system
    content      TEXT NOT NULL DEFAULT '',
    route        TEXT NOT NULL DEFAULT '{}',        -- JSON routing decision for assistant messages
    status       TEXT NOT NULL DEFAULT 'done',      -- pending | done | failed
    model_ref    TEXT,                              -- 'provider/model' as in lab_models.id, NULL if no model ran
    tokens_in    INTEGER,
    tokens_out   INTEGER,
    cost         REAL,
    usage_source TEXT NOT NULL DEFAULT 'unavailable', -- measured | unavailable (chat never stores estimates)
    wall_ms      INTEGER,
    error        TEXT,
    created_at   TEXT NOT NULL,
    CHECK (usage_source IN ('measured','unavailable')),
    CHECK (usage_source = 'measured' OR (tokens_in IS NULL AND tokens_out IS NULL AND cost IS NULL))
);
CREATE INDEX idx_chat_messages_thread ON chat_messages(thread_id, created_at);
