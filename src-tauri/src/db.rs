use rusqlite::{Connection, params};
use std::sync::Mutex;
use uuid::Uuid;

pub struct Db(pub Mutex<Connection>);

pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn uid() -> String {
    Uuid::new_v4().to_string()
}

pub fn init(app_dir: &std::path::Path) -> Connection {
    let db_path = app_dir.join("studio-os.db");
    let conn = Connection::open(&db_path).expect("failed to open database");
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;",
    )
    .expect("failed to set pragmas");
    migrate(&conn);
    seed(&conn);
    crate::lab::migrate(&conn);
    crate::lab::ensure_project(&conn);
    run_migrations(&conn, &db_path).expect("database migration failed; your data was not changed");
    conn
}

/// Ordered, numbered migrations applied once each. The inline `migrate()` and `lab::migrate()`
/// remain the idempotent version-0 baseline and always run first.
const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "production_core", include_str!("../migrations/0001_production_core.sql")),
    (2, "chat", include_str!("../migrations/0002_chat.sql")),
    (3, "knowledge_identity", include_str!("../migrations/0003_knowledge_identity.sql")),
    (4, "category_backfill", include_str!("../migrations/0004_category_backfill.sql")),
    (5, "capabilities", include_str!("../migrations/0005_capabilities.sql")),
    (6, "executions", include_str!("../migrations/0006_executions.sql")),
    (7, "office", include_str!("../migrations/0007_office.sql")),
    (8, "campaigns", include_str!("../migrations/0008_campaigns.sql")),
];

pub fn run_migrations(conn: &Connection, db_path: &std::path::Path) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at TEXT NOT NULL);",
    )
    .map_err(|e| e.to_string())?;
    let applied: i64 = conn
        .query_row("SELECT IFNULL(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let pending: Vec<_> = MIGRATIONS.iter().filter(|m| m.0 > applied).collect();
    if pending.is_empty() {
        return Ok(());
    }
    // Back up the database file before touching it. Abort if the backup cannot be made.
    if db_path.exists() {
        let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        let name = format!("studio-os.db.bak-before-{:04}", pending[0].0);
        let backup = db_path.with_file_name(name);
        if !backup.exists() {
            std::fs::copy(db_path, &backup).map_err(|e| format!("cannot back up database to {}: {e}", backup.display()))?;
        }
    }
    for (version, name, sql) in pending {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute_batch(sql).map_err(|e| format!("migration {version:04}_{name} failed: {e}"))?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            params![version, name, now()],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn migrate(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS projects (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            department TEXT NOT NULL DEFAULT 'design',
            status TEXT NOT NULL DEFAULT 'planning',
            client_id TEXT,
            description TEXT NOT NULL DEFAULT '',
            priority TEXT NOT NULL DEFAULT 'medium',
            color TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            is_sample INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS tasks (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL,
            title TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'backlog',
            assigned_agent TEXT,
            priority TEXT NOT NULL DEFAULT 'medium',
            due TEXT,
            created_at TEXT NOT NULL,
            completed_at TEXT,
            is_sample INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS clients (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            company TEXT NOT NULL DEFAULT '',
            email TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'active',
            notes TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            is_sample INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS ideas (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            body TEXT NOT NULL DEFAULT '',
            tags TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'spark',
            created_at TEXT NOT NULL,
            is_sample INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS agents (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            role TEXT NOT NULL,
            department TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'idle',
            autonomy_level INTEGER NOT NULL DEFAULT 1,
            provider TEXT NOT NULL DEFAULT 'simulation',
            model TEXT NOT NULL DEFAULT 'studio-sim-v1',
            color TEXT NOT NULL DEFAULT '#8b5cf6',
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS agent_runs (
            id TEXT PRIMARY KEY,
            agent_id TEXT NOT NULL,
            task_id TEXT,
            project_id TEXT,
            status TEXT NOT NULL DEFAULT 'running',
            mode TEXT NOT NULL DEFAULT 'simulated',
            started_at TEXT NOT NULL,
            finished_at TEXT,
            tokens_in INTEGER,
            tokens_out INTEGER,
            cost_estimate REAL,
            cost_measured INTEGER NOT NULL DEFAULT 0,
            output TEXT NOT NULL DEFAULT '',
            progress TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS calendar_events (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            date TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT 'milestone',
            notes TEXT NOT NULL DEFAULT '',
            is_sample INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );",
    )
    .expect("failed to run migrations");
    // Runs of sample projects are flagged so they can be hidden/cleared without touching real runs.
    let _ = conn.execute("ALTER TABLE agent_runs ADD COLUMN is_sample INTEGER NOT NULL DEFAULT 0", []);
    let _ = conn.execute("UPDATE agent_runs SET is_sample = 1 WHERE is_sample = 0 AND project_id IN (SELECT id FROM projects WHERE is_sample = 1)", []);
}

pub fn seed(conn: &Connection) {
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM agents", [], |r| r.get(0))
        .unwrap_or(0);
    if count > 0 {
        return;
    }
    seed_core(conn);
}

/// First run: the studio team and default settings only. No demo projects, clients or runs.
pub fn seed_core(conn: &Connection) {
    let t = now();

    // ---- Agents (the production team) ----
    let agents = vec![
        ("Vera", "Studio Director", "operations", "#f59e0b", 2, "Sets direction, prioritises work, approves autonomous runs."),
        ("Atlas", "Producer", "operations", "#10b981", 1, "Breaks projects into tasks, assigns agents, tracks deadlines."),
        ("Sage", "Researcher", "operations", "#38bdf8", 1, "Gathers references, analyses briefs, prepares context packs."),
        ("Pixel", "Designer", "design", "#ec4899", 1, "Produces UI concepts, brand systems and visual assets."),
        ("Forge", "Developer", "app", "#06b6d4", 2, "Builds app features, fixes bugs, writes technical spikes."),
        ("Reel", "Video Creator", "video", "#f43f5e", 1, "Scripts, storyboards and assembles video cuts."),
        ("Bits", "Game Developer", "game", "#8b5cf6", 2, "Prototypes gameplay mechanics and game systems."),
        ("Sentinel", "QA", "game", "#84cc16", 1, "Tests builds, logs defects, verifies fixes."),
        ("Bridge", "Account Manager", "clients", "#f97316", 0, "Drafts client updates, prepares review decks, tracks feedback."),
    ];
    for (name, role, dept, color, autonomy, _desc) in agents {
        conn.execute(
            "INSERT INTO agents (id, name, role, department, status, autonomy_level, provider, model, color, created_at)
             VALUES (?1, ?2, ?3, ?4, 'idle', ?5, 'simulation', 'studio-sim-v1', ?6, ?7)",
            params![uid(), name, role, dept, autonomy, color, t],
        )
        .unwrap();
    }

    // ---- Settings ----
    let settings = vec![
        ("autonomy_level", "1"),
        ("provider_mode", "simulation"),
        ("openai_base_url", "https://api.openai.com/v1"),
        ("openai_model", "gpt-4o-mini"),
        ("openai_api_key", ""),
        ("studio_name", "My Studio"),
    ];
    for (k, v) in settings {
        conn.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
            params![k, v],
        )
        .unwrap();
    }
}

/// Demo content, available to tests only. Never seeded into a real database.
#[cfg(test)]
pub fn seed_data(conn: &Connection) {
    seed_core(conn);
    seed_samples(conn);
}

#[cfg(test)]
fn seed_samples(conn: &Connection) {
    let t = now();

    // ---- Clients ----
    let clients = vec![
        ("Lumen Games", "Lumen Games S.L.", "hello@lumengames.example", "active", "Indie game studio. Wants a playable prototype of 'Nebula Drift' by Q1."),
        ("Cerro Verde", "Cerro Verde Olive Co.", "brand@cerroverde.example", "active", "Olive oil producer rebranding. Prefers warm, editorial visual language."),
        ("Olive & Salt", "Olive & Salt Restaurant", "hola@oliveandsalt.example", "prospect", "Seville restaurant group. Interested in a seasonal social campaign."),
        ("Northwind Audio", "Northwind Audio Ltd.", "team@northwind.example", "active", "Podcast network. Needs teaser videos and cover art for 3 shows."),
    ];
    let mut client_ids = vec![];
    for (name, company, email, status, notes) in clients {
        let id = uid();
        conn.execute(
            "INSERT INTO clients (id, name, company, email, status, notes, created_at, is_sample)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)",
            params![id, name, company, email, status, notes, t],
        )
        .unwrap();
        client_ids.push(id);
    }

    // ---- Projects ----
    let projects = vec![
        ("Nebula Drift — playable prototype", "game", "active", Some(client_ids[0].clone()), "Vertical slice for Lumen Games: core flight loop, 2 levels, juice pass.", "high", "#8b5cf6"),
        ("Studio OS launch film", "video", "active", None, "90-second film introducing the studio. Script locked, editing in progress.", "high", "#f43f5e"),
        ("Cerro Verde brand system", "design", "review", Some(client_ids[1].clone()), "Full rebrand: logo, packaging direction, brand book. Awaiting client review.", "medium", "#ec4899"),
        ("Portfolio site v3", "app", "active", None, "Personal portfolio rebuild with case studies and motion.", "medium", "#06b6d4"),
        ("Olive & Salt seasonal campaign", "media", "planning", Some(client_ids[2].clone()), "Winter menu social campaign. Concept pending client approval.", "low", "#f59e0b"),
        ("Northwind podcast teasers", "video", "done", Some(client_ids[3].clone()), "Three 30s teaser cuts delivered. Client approved.", "medium", "#f43f5e"),
    ];
    let mut project_ids = vec![];
    for (name, dept, status, client_id, description, priority, color) in projects {
        let id = uid();
        conn.execute(
            "INSERT INTO projects (id, name, department, status, client_id, description, priority, color, created_at, updated_at, is_sample)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, 1)",
            params![id, name, dept, status, client_id, description, priority, color, t],
        )
        .unwrap();
        project_ids.push(id);
    }

    // ---- Tasks ----
    let tasks: Vec<(String, &str, &str, &str, Option<&str>, &str)> = vec![
        (project_ids[0].clone(), "Implement ship handling and dash physics", "Tune the flight feel: drift, boost, screen shake.", "running", Some("Bits"), "high"),
        (project_ids[0].clone(), "Level 2 blockout", "Greybox the second level, verify pacing.", "assigned", Some("Bits"), "medium"),
        (project_ids[0].clone(), "QA pass on build 0.4", "Test the new build, log defects with repro steps.", "backlog", Some("Sentinel"), "medium"),
        (project_ids[0].clone(), "Prepare client update deck", "Summarise progress and next milestones for Lumen.", "backlog", Some("Bridge"), "low"),
        (project_ids[1].clone(), "Edit assembly v2", "Cut down to 90s, tighten the opening.", "running", Some("Reel"), "high"),
        (project_ids[1].clone(), "Sound design pass", "Pick tracks, mix dialogue and SFX.", "assigned", Some("Reel"), "medium"),
        (project_ids[1].clone(), "Colour grade", "Grade the locked cut.", "backlog", None, "medium"),
        (project_ids[2].clone(), "Packaging dieline mockups", "Three packaging directions for review.", "review", Some("Pixel"), "high"),
        (project_ids[2].clone(), "Brand book layout", "Lay out the brand book in the new grid.", "assigned", Some("Pixel"), "medium"),
        (project_ids[3].clone(), "Case study template", "Design the reusable case study layout.", "done", Some("Pixel"), "medium"),
        (project_ids[3].clone(), "Motion pass on hero section", "Add scroll-driven motion to the hero.", "assigned", Some("Forge"), "low"),
        (project_ids[4].clone(), "Campaign concept board", "Moodboard and 3 concept routes for winter menu.", "backlog", Some("Pixel"), "medium"),
        (project_ids[4].clone(), "Content calendar draft", "Draft a 6-week posting calendar.", "backlog", Some("Bridge"), "low"),
        (project_ids[5].clone(), "Deliver final masters", "Deliver 3 teasers in 16:9 and 9:16.", "done", Some("Reel"), "high"),
    ];
    for (project_id, title, description, status, agent, priority) in tasks {
        let agent_id = agent.and_then(|name| {
            conn.query_row("SELECT id FROM agents WHERE name = ?1", params![name], |r| r.get::<_, String>(0))
                .ok()
        });
        let completed_at = if status == "done" { Some(t.clone()) } else { None };
        conn.execute(
            "INSERT INTO tasks (id, project_id, title, description, status, assigned_agent, priority, created_at, completed_at, is_sample)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1)",
            params![uid(), project_id, title, description, status, agent_id, priority, t, completed_at],
        )
        .unwrap();
    }

    // ---- Ideas ----
    let ideas = vec![
        ("Procedural studio ambience", "Generate ambient audio loops per department that react to project activity.", "audio, experiment"),
        ("Agent memory graph", "Local graph of what each agent knows, to give tasks proper context.", "ai, architecture"),
        ("Weekly auto-review", "A Friday run that summarises the week across projects and drafts next week's priorities.", "automation"),
        ("Client portal (local)", "Read-only local web view to share progress with clients over Tailscale.", "clients, web"),
        ("Game jam mode", "A timed mode that spins up a mini project with agent teams.", "games, fun"),
    ];
    for (title, body, tags) in ideas {
        conn.execute(
            "INSERT INTO ideas (id, title, body, tags, status, created_at, is_sample) VALUES (?1, ?2, ?3, ?4, 'spark', ?5, 1)",
            params![uid(), title, body, tags, t],
        )
        .unwrap();
    }

    // ---- Calendar ----
    let today = chrono::Local::now().date_naive();
    let events = vec![
        (today.format("%Y-%m-%d").to_string(), "Nebula Drift build 0.4 to Lumen", "deadline"),
        ((today + chrono::Duration::days(2)).format("%Y-%m-%d").to_string(), "Cerro Verde brand review call", "call"),
        ((today + chrono::Duration::days(4)).format("%Y-%m-%d").to_string(), "Studio OS launch film publish", "publish"),
        ((today + chrono::Duration::days(7)).format("%Y-%m-%d").to_string(), "Portfolio v3 milestone: case studies", "milestone"),
    ];
    for (date, title, kind) in events {
        conn.execute(
            "INSERT INTO calendar_events (id, title, date, kind, notes, is_sample) VALUES (?1, ?2, ?3, ?4, '', 1)",
            params![uid(), title, date, kind],
        )
        .unwrap();
    }

    // ---- Sample agent runs (history for the control room) ----
    let runs = vec![
        ("Bits", project_ids[0].clone(), "done", "Simulated gameplay tuning pass for build 0.4.", 1240, 860),
        ("Reel", project_ids[1].clone(), "done", "Simulated edit assembly notes for the launch film.", 980, 540),
        ("Pixel", project_ids[2].clone(), "awaiting_approval", "Simulated packaging direction options for Cerro Verde.", 1520, 1100),
        ("Sage", project_ids[4].clone(), "done", "Simulated reference pack for the Olive & Salt campaign.", 760, 420),
    ];
    for (agent_name, project_id, status, output, tin, tout) in runs {
        let agent_id: String = conn
            .query_row("SELECT id FROM agents WHERE name = ?1", params![agent_name], |r| r.get(0))
            .unwrap();
        let started = (chrono::Local::now() - chrono::Duration::hours(6)).format("%Y-%m-%d %H:%M:%S").to_string();
        let finished = (chrono::Local::now() - chrono::Duration::hours(5)).format("%Y-%m-%d %H:%M:%S").to_string();
        let cost = (tin + tout) as f64 * 0.00001;
        conn.execute(
            "INSERT INTO agent_runs (id, agent_id, task_id, project_id, status, mode, started_at, finished_at, tokens_in, tokens_out, cost_estimate, cost_measured, output, progress, is_sample)
             VALUES (?1, ?2, NULL, ?3, ?4, 'simulated', ?5, ?6, ?7, ?8, ?9, 0, ?10, 'completed', 1)",
            params![uid(), agent_id, project_id, status, started, finished, tin, tout, cost, output],
        )
        .unwrap();
    }
}

/// Removes only rows flagged as demo content. Real projects, runs and benchmark history are untouched.
pub fn clear_sample_rows(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "DELETE FROM agent_runs WHERE is_sample = 1;
         DELETE FROM tasks WHERE is_sample = 1 OR project_id IN (SELECT id FROM projects WHERE is_sample = 1);
         DELETE FROM projects WHERE is_sample = 1;
         DELETE FROM clients WHERE is_sample = 1;
         DELETE FROM ideas WHERE is_sample = 1;
         DELETE FROM calendar_events WHERE is_sample = 1;",
    )
}

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
        .ok()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![key, value],
    )
    .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate(&conn);
        seed_data(&conn);
        conn
    }

    #[test]
    fn seeds_all_entities() {
        let conn = mem_db();
        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(count("agents"), 9);
        assert_eq!(count("projects"), 6);
        assert_eq!(count("tasks"), 14);
        assert_eq!(count("clients"), 4);
        assert_eq!(count("ideas"), 5);
        assert_eq!(count("calendar_events"), 4);
        assert_eq!(count("agent_runs"), 4);
    }

    #[test]
    fn sample_rows_are_flagged() {
        let conn = mem_db();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM projects WHERE is_sample = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 6);
        let n_real: i64 = conn
            .query_row("SELECT COUNT(*) FROM projects WHERE is_sample = 0", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n_real, 0);
    }

    #[test]
    fn settings_roundtrip() {
        let conn = mem_db();
        set_setting(&conn, "test_key", "test_value");
        assert_eq!(get_setting(&conn, "test_key").as_deref(), Some("test_value"));
        set_setting(&conn, "test_key", "updated");
        assert_eq!(get_setting(&conn, "test_key").as_deref(), Some("updated"));
    }

    #[test]
    fn seed_is_idempotent_on_existing_db() {
        let conn = mem_db();
        // seed() checks for existing data and must not duplicate rows
        seed(&conn);
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM agents", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 9);
    }

    #[test]
    fn first_run_has_no_demo_content() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn);
        seed(&conn);
        let count = |t: &str| -> i64 { conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0)).unwrap() };
        assert_eq!(count("agents"), 9, "the studio team is still seeded");
        for t in ["projects", "tasks", "clients", "ideas", "calendar_events", "agent_runs"] {
            assert_eq!(count(t), 0, "{t} must be empty on first run");
        }
        assert_eq!(get_setting(&conn, "studio_name").as_deref(), Some("My Studio"));
    }

    #[test]
    fn clearing_demo_rows_keeps_real_data_and_real_runs() {
        let conn = mem_db();
        conn.execute("INSERT INTO projects (id, name, department, status, description, priority, created_at, updated_at, is_sample) VALUES ('real','Mine','app','active','','high','t','t',0)", []).unwrap();
        let agent: String = conn.query_row("SELECT id FROM agents LIMIT 1", [], |r| r.get(0)).unwrap();
        conn.execute("INSERT INTO agent_runs (id, agent_id, project_id, status, mode, started_at, output, progress, is_sample) VALUES ('r-real', ?1, 'real', 'done', 'live', 't', '', '', 0)", params![agent]).unwrap();
        clear_sample_rows(&conn).unwrap();
        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT COUNT(*) FROM projects"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM agent_runs"), 1, "the real run must survive");
        assert_eq!(count("SELECT COUNT(*) FROM clients"), 0);
        assert_eq!(count("SELECT COUNT(*) FROM agents"), 9, "agents are never cleared");
    }

    #[test]
    fn migration_upgrades_a_v1_database_and_flags_sample_runs() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn);
        seed_data(&conn);
        // Simulate a 0.1.0 database: runs have no sample flag yet.
        conn.execute("UPDATE agent_runs SET is_sample = 0", []).unwrap();
        migrate(&conn); // idempotent, backfills
        let flagged: i64 = conn.query_row("SELECT COUNT(*) FROM agent_runs WHERE is_sample = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(flagged, 4);
    }

    #[test]
    fn settings_persist_across_reopen() {
        let dir = std::env::temp_dir().join(format!("studio_os_settings_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        {
            let conn = init(&dir);
            set_setting(&conn, "auto_update_check", "0");
            set_setting(&conn, "lab_rayito_url", "http://example.invalid:11434");
        }
        let conn = init(&dir);
        assert_eq!(get_setting(&conn, "auto_update_check").as_deref(), Some("0"));
        assert_eq!(get_setting(&conn, "lab_rayito_url").as_deref(), Some("http://example.invalid:11434"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
