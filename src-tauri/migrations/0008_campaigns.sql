-- 0008: campaigns group ordinary executions into phases with approval gates. Executions are unchanged;
-- a phase points at the execution that did its work, and keeps earlier attempts in `history`.
CREATE TABLE campaigns (
    id          TEXT PRIMARY KEY,
    project_id  TEXT,
    client_id   TEXT,
    title       TEXT NOT NULL,
    brief       TEXT NOT NULL DEFAULT '',
    state       TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active','paused','done','cancelled')),
    config      TEXT NOT NULL DEFAULT '{}',   -- media_root, formats, brand_json, target_pieces
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE TABLE campaign_phases (
    id           TEXT PRIMARY KEY,
    campaign_id  TEXT NOT NULL REFERENCES campaigns(id),
    phase        TEXT NOT NULL CHECK (phase IN ('inventory','creative','edit','qa','copy','publish')),
    state        TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending','running','review','approved','rejected','failed','blocked')),
    gate         TEXT NOT NULL DEFAULT 'none',  -- none | plan | visual | captions | publication
    attempt      INTEGER NOT NULL DEFAULT 0,
    execution_id TEXT,
    history      TEXT NOT NULL DEFAULT '[]',    -- earlier attempts: [{attempt, execution_id, state, note, at}]
    artifacts    TEXT NOT NULL DEFAULT '[]',    -- [{label, path, kind, attempt}]
    note         TEXT,
    updated_at   TEXT NOT NULL,
    UNIQUE (campaign_id, phase)
);
CREATE TABLE campaign_pieces (
    id           TEXT PRIMARY KEY,
    campaign_id  TEXT NOT NULL REFERENCES campaigns(id),
    position     INTEGER NOT NULL,
    title        TEXT NOT NULL,
    concept      TEXT NOT NULL DEFAULT '',
    spec         TEXT NOT NULL DEFAULT '{}',    -- editing spec, versioned
    spec_version INTEGER NOT NULL DEFAULT 1,
    spec_history TEXT NOT NULL DEFAULT '[]',
    export_path  TEXT,
    qa           TEXT NOT NULL DEFAULT '{}',
    claims       TEXT NOT NULL DEFAULT '[]',    -- fact registry: confirmed | pending | unverified | not_applicable
    copy         TEXT NOT NULL DEFAULT '{}',    -- instagram, facebook, hook, cta, hashtags, date, time
    publications TEXT NOT NULL DEFAULT '{}',    -- per platform: state, approval bound to caption and file
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);
CREATE INDEX idx_campaign_pieces ON campaign_pieces(campaign_id, position);
