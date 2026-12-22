-- 0003: reviewable knowledge and named department leads.
-- Knowledge: every imported item carries provenance, a date, a confidence and a review state.
-- Existing rows (repo evidence read by the adapter) stay active ('approved').
ALTER TABLE context_items ADD COLUMN review_status TEXT NOT NULL DEFAULT 'approved';  -- pending | approved | rejected
ALTER TABLE context_items ADD COLUMN category      TEXT NOT NULL DEFAULT 'general';   -- instruction | decision | technical | design | client | workflow | deliverable | history | proposal | asset | general
ALTER TABLE context_items ADD COLUMN confidence    TEXT NOT NULL DEFAULT 'unrated';   -- high | medium | low | unrated
ALTER TABLE context_items ADD COLUMN source_date   TEXT;                              -- file modification date or conversation date, not a claim about content
ALTER TABLE context_items ADD COLUMN origin        TEXT NOT NULL DEFAULT '';          -- e.g. folder-import:<name>, chatgpt-export, claude-export
ALTER TABLE context_items ADD COLUMN reviewed_at   TEXT;
CREATE INDEX idx_context_review ON context_items(project_id, review_status);

-- Agents: a named lead per room.
ALTER TABLE agents ADD COLUMN lead_of TEXT;   -- room id this agent leads, NULL for specialists
ALTER TABLE agents ADD COLUMN avatar  TEXT;   -- sprite key

-- Re-home three seeded agents (rows, ids and run history are kept; only room and title change).
UPDATE agents SET department = 'game',   role = 'Game Lab Lead',            lead_of = 'game',   avatar = 'pixel' WHERE name = 'Pixel';
UPDATE agents SET department = 'design', role = 'Design & Research Lead',   lead_of = 'design', avatar = 'vera'  WHERE name = 'Vera';
UPDATE agents SET department = 'ai',     role = 'AI Lab Lead',              lead_of = 'ai',     avatar = 'atlas' WHERE name = 'Atlas';

-- New leads. Skipped if an agent with that name already exists.
INSERT INTO agents (id, name, role, department, status, autonomy_level, provider, model, color, created_at, lead_of, avatar)
SELECT 'agent-nora', 'Nora', 'Receptionist and Studio Coordinator', 'operations', 'idle', 1, 'simulation', 'studio-sim-v1', '#2350e8', datetime('now','localtime'), 'studio', 'nora'
WHERE NOT EXISTS (SELECT 1 FROM agents WHERE name = 'Nora');
INSERT INTO agents (id, name, role, department, status, autonomy_level, provider, model, color, created_at, lead_of, avatar)
SELECT 'agent-dante', 'Dante', 'Video Production Lead', 'video', 'idle', 1, 'simulation', 'studio-sim-v1', '#e0523a', datetime('now','localtime'), 'video', 'dante'
WHERE NOT EXISTS (SELECT 1 FROM agents WHERE name = 'Dante');
INSERT INTO agents (id, name, role, department, status, autonomy_level, provider, model, color, created_at, lead_of, avatar)
SELECT 'agent-ada', 'Ada', 'App Factory Lead', 'app', 'idle', 1, 'simulation', 'studio-sim-v1', '#1b9aa6', datetime('now','localtime'), 'app', 'ada'
WHERE NOT EXISTS (SELECT 1 FROM agents WHERE name = 'Ada');
INSERT INTO agents (id, name, role, department, status, autonomy_level, provider, model, color, created_at, lead_of, avatar)
SELECT 'agent-leo', 'Leo', 'Client Services Lead', 'clients', 'idle', 1, 'simulation', 'studio-sim-v1', '#3fa05a', datetime('now','localtime'), 'clients', 'leo'
WHERE NOT EXISTS (SELECT 1 FROM agents WHERE name = 'Leo');
INSERT INTO agents (id, name, role, department, status, autonomy_level, provider, model, color, created_at, lead_of, avatar)
SELECT 'agent-coco', 'Coco', 'Media & Social Lead', 'media', 'idle', 1, 'simulation', 'studio-sim-v1', '#e0a21c', datetime('now','localtime'), 'media', 'coco'
WHERE NOT EXISTS (SELECT 1 FROM agents WHERE name = 'Coco');
