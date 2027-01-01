//! The shape of the database changes with time. Each change has a number, kept in the file
//! itself (`user_version`), and runs once.
//!
//! To change the database: add a step at the end of `MIGRATIONS`, never edit the ones before it.

use sqlx::{AssertSqlSafe, Connection, SqliteConnection, SqlitePool};
use std::path::Path;

enum Migration {
    Sql(&'static str),
    /// What databases had before they were numbered: some already have a part of it.
    Unnumbered,
}

const MIGRATIONS: &[Migration] = &[
    Migration::Unnumbered,
    // 2: runs belong to a project. What ran is kept once, and so are the questions asked.
    Migration::Sql(
        "CREATE TABLE projects (
            id INTEGER PRIMARY KEY,
            path TEXT NOT NULL UNIQUE,
            created_at TEXT NOT NULL
        );
        CREATE TABLE workflow_snapshots (
            hash TEXT PRIMARY KEY,
            content_json TEXT NOT NULL
        );
        CREATE TABLE approvals (
            id INTEGER PRIMARY KEY,
            run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
            node_id TEXT NOT NULL,
            node_name TEXT NOT NULL,
            reason TEXT,
            command TEXT,
            requested_at TEXT NOT NULL,
            decided_at TEXT,
            decision TEXT
        );
        CREATE INDEX idx_approvals_run ON approvals(run_id);

        -- Without a project: made before it was recorded. Shown apart, never guessed.
        ALTER TABLE runs ADD COLUMN project_id INTEGER REFERENCES projects(id);
        ALTER TABLE runs ADD COLUMN snapshot_hash TEXT REFERENCES workflow_snapshots(hash);
        INSERT INTO projects (path, created_at)
            SELECT project_path, MIN(started_at) FROM runs WHERE project_path <> '' GROUP BY project_path;
        INSERT OR IGNORE INTO workflow_snapshots (hash, content_json)
            SELECT COALESCE(NULLIF(pipeline_hash, ''), id), pipeline_json FROM runs WHERE pipeline_json IS NOT NULL;
        UPDATE runs SET
            project_id = (SELECT id FROM projects WHERE path = project_path),
            snapshot_hash = CASE WHEN pipeline_json IS NOT NULL THEN COALESCE(NULLIF(pipeline_hash, ''), id) END;
        ALTER TABLE runs DROP COLUMN project_path;
        ALTER TABLE runs DROP COLUMN pipeline_json;
        ALTER TABLE runs DROP COLUMN pipeline_hash;
        CREATE INDEX idx_runs_project ON runs(project_id, started_at DESC);

        -- Costs are read without going through the outputs, which are large.
        DROP INDEX IF EXISTS idx_run_steps_cost;
        DROP INDEX IF EXISTS idx_run_steps_run_id;
        CREATE INDEX idx_run_steps_run ON run_steps(run_id, cost_usd);",
    ),
    // 3: what the user wrote with an answer.
    Migration::Sql("ALTER TABLE approvals ADD COLUMN comment TEXT;"),
    // 4: what a model read and wrote, and the results of a step that have a name.
    Migration::Sql(
        "ALTER TABLE run_steps ADD COLUMN input_tokens INTEGER;
        ALTER TABLE run_steps ADD COLUMN output_tokens INTEGER;
        ALTER TABLE run_steps ADD COLUMN results_json TEXT;
        DROP INDEX IF EXISTS idx_run_steps_run;
        CREATE INDEX idx_run_steps_run ON run_steps(run_id, cost_usd, input_tokens, output_tokens);",
    ),
    // 5: how a run was asked for, and the pipelines that the user lets start by themselves.
    Migration::Sql(
        "ALTER TABLE runs ADD COLUMN how_json TEXT;
        CREATE TABLE triggers (
            project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            pipeline_id TEXT NOT NULL,
            checked_at TEXT NOT NULL,
            last_run_at TEXT,
            PRIMARY KEY (project_id, pipeline_id)
        );",
    ),
    // 6: what each model cost, the files that changed during a run, a budget for each project.
    Migration::Sql(
        "CREATE TABLE model_costs (
            id INTEGER PRIMARY KEY,
            run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
            model TEXT NOT NULL,
            cost_usd REAL,
            input_tokens INTEGER NOT NULL,
            output_tokens INTEGER NOT NULL
        );
        CREATE INDEX idx_model_costs_run ON model_costs(run_id, model, cost_usd, input_tokens, output_tokens);
        -- Until now only the model asked for was recorded, not the one that answered. Never guessed.
        INSERT INTO model_costs (run_id, model, cost_usd, input_tokens, output_tokens)
            SELECT run_id, '', cost_usd, COALESCE(input_tokens, 0), COALESCE(output_tokens, 0) FROM run_steps
            WHERE cost_usd IS NOT NULL OR input_tokens IS NOT NULL;
        ALTER TABLE runs ADD COLUMN files_json TEXT;
        ALTER TABLE projects ADD COLUMN month_budget_usd REAL;",
    ),
    // 7: tasks, what users say, and what happened to them. A run can work on a task.
    // Numbers of tasks are never used twice: the history may still mention them.
    Migration::Sql(
        "CREATE TABLE tasks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            title TEXT NOT NULL,
            details TEXT NOT NULL,
            state TEXT NOT NULL,
            rank INTEGER NOT NULL,
            created_at TEXT NOT NULL,
            moved_at TEXT NOT NULL
        );
        CREATE INDEX idx_tasks_project ON tasks(project_id, state, rank);
        CREATE TABLE feedback (
            id INTEGER PRIMARY KEY,
            project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            text TEXT NOT NULL,
            source TEXT NOT NULL,
            created_at TEXT NOT NULL,
            task_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
            aside INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX idx_feedback_project ON feedback(project_id, created_at DESC);
        CREATE INDEX idx_feedback_task ON feedback(task_id);
        CREATE TABLE activity (
            id INTEGER PRIMARY KEY,
            project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            at TEXT NOT NULL,
            what TEXT NOT NULL,
            title TEXT NOT NULL,
            detail TEXT,
            task_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL
        );
        CREATE INDEX idx_activity_project ON activity(project_id, at DESC);
        CREATE INDEX idx_activity_task ON activity(task_id);
        ALTER TABLE runs ADD COLUMN task_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL;
        CREATE INDEX idx_runs_task ON runs(task_id, started_at DESC) WHERE task_id IS NOT NULL;",
    ),
];

/// The shape this version knows.
pub const LATEST: usize = MIGRATIONS.len();

const UNNUMBERED: &str = "
    CREATE TABLE IF NOT EXISTS runs (
        id TEXT PRIMARY KEY,
        pipeline_name TEXT NOT NULL,
        started_at TEXT NOT NULL,
        finished_at TEXT,
        status TEXT NOT NULL DEFAULT 'running',
        trigger_input TEXT,
        resumed_from TEXT,
        failed_node_id TEXT,
        pipeline_hash TEXT
    );
    CREATE TABLE IF NOT EXISTS run_steps (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        run_id TEXT NOT NULL,
        node_id TEXT NOT NULL,
        node_name TEXT,
        started_at TEXT,
        finished_at TEXT,
        status TEXT NOT NULL DEFAULT 'pending',
        exit_code INTEGER,
        log_output TEXT,
        attempt INTEGER DEFAULT 1,
        cost_usd REAL,
        model TEXT,
        approval_state TEXT,
        instructions_hash TEXT,
        FOREIGN KEY (run_id) REFERENCES runs(id)
    );
    CREATE INDEX IF NOT EXISTS idx_run_steps_cache ON run_steps(instructions_hash, status);
    CREATE INDEX IF NOT EXISTS idx_runs_started_at ON runs(started_at DESC);
    CREATE INDEX IF NOT EXISTS idx_runs_pipeline_name ON runs(pipeline_name);
    CREATE INDEX IF NOT EXISTS idx_runs_status ON runs(status);";

/// Columns added over time, before changes were numbered.
const ADDED_COLUMNS: &[(&str, &str, &str)] = &[
    ("runs", "pipeline_hash", "TEXT"),
    ("runs", "pipeline_json", "TEXT"),
    ("runs", "project_path", "TEXT"),
    ("run_steps", "iteration_index", "INTEGER"),
    ("run_steps", "loop_parent_id", "TEXT"),
    ("run_steps", "step_key", "TEXT"),
];

async fn add_missing_columns(db: &mut SqliteConnection) -> Result<(), sqlx::Error> {
    for (table, column, kind) in ADDED_COLUMNS {
        let known: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info(?) WHERE name = ?")
            .bind(table)
            .bind(column)
            .fetch_one(&mut *db)
            .await?;
        if known == 0 {
            let sql = format!("ALTER TABLE {} ADD COLUMN {} {}", table, column, kind);
            sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut *db).await?;
        }
    }
    Ok(())
}

/// Entirely, or not at all: the number changes along with the rest.
async fn apply(db: &mut SqliteConnection, number: usize, migration: &Migration) -> Result<(), sqlx::Error> {
    let mut all = db.begin().await?;
    match migration {
        Migration::Sql(sql) => {
            sqlx::raw_sql(*sql).execute(&mut *all).await?;
        }
        Migration::Unnumbered => {
            sqlx::raw_sql(UNNUMBERED).execute(&mut *all).await?;
            add_missing_columns(&mut all).await?;
        }
    }
    sqlx::raw_sql(AssertSqlSafe(format!("PRAGMA user_version = {}", number))).execute(&mut *all).await?;
    all.commit().await
}

/// Copy the whole database, including what is not yet in its main file.
async fn back_up(db: &mut SqliteConnection, copy: &Path) -> Result<(), String> {
    let partial = copy.with_extension("partial");
    let _ = std::fs::remove_file(&partial);
    let copied = sqlx::query("VACUUM INTO ?").bind(partial.to_string_lossy().as_ref()).execute(db).await;
    copied.map_err(|e| e.to_string())?;
    std::fs::rename(&partial, copy).map_err(|e| e.to_string())
}

/// Bring the database up to date. A copy named after its number is first left in `copies`.
pub async fn run(pool: &SqlitePool, copies: &Path) -> Result<(), String> {
    let mut db = pool.acquire().await.map_err(|e| e.to_string())?;
    let read = |e: sqlx::Error| format!("The history could not be read: {}", e);
    let version: i64 = sqlx::query_scalar("PRAGMA user_version").fetch_one(&mut *db).await.map_err(read)?;
    let version = version as usize;
    if version > LATEST {
        return Err("The history was made with a newer version of AgentFlow. Update the app to use it".into());
    }
    let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master").fetch_one(&mut *db).await.map_err(read)?;
    if version < LATEST && tables > 0 {
        let copy = copies.join(format!("agentflow.v{}.db", version));
        back_up(&mut db, &copy)
            .await
            .map_err(|e| format!("The history must be brought up to date, but it could not be copied first: {}", e))?;
        log::info!("The history was copied to {}", copy.display());
    }
    for (i, migration) in MIGRATIONS.iter().enumerate().skip(version) {
        apply(&mut db, i + 1, migration)
            .await
            .map_err(|e| format!("The history could not be brought up to date (step {}): {}", i + 1, e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use sqlx::Row;
    use std::path::PathBuf;

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("agentflow-db-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }
        async fn connect(&self, file: &str) -> SqlitePool {
            SqlitePool::connect(&format!("sqlite:{}?mode=rwc", self.0.join(file).display())).await.unwrap()
        }
        /// A database as an older version left it.
        async fn with(&self, sql: &'static str) {
            let pool = self.connect("agentflow.db").await;
            sqlx::raw_sql(sql).execute(&pool).await.unwrap();
            pool.close().await;
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn count(pool: &SqlitePool, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
    }

    /// As the first public version made it: no project, no pipeline kept.
    const FIRST: &str = "
        CREATE TABLE runs (id TEXT PRIMARY KEY, pipeline_name TEXT NOT NULL, started_at TEXT NOT NULL, finished_at TEXT,
            status TEXT NOT NULL DEFAULT 'running', trigger_input TEXT, resumed_from TEXT, failed_node_id TEXT);
        CREATE TABLE run_steps (id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT NOT NULL, node_id TEXT NOT NULL, node_name TEXT,
            started_at TEXT, finished_at TEXT, status TEXT NOT NULL DEFAULT 'pending', exit_code INTEGER, log_output TEXT,
            attempt INTEGER DEFAULT 1, cost_usd REAL, model TEXT, approval_state TEXT, instructions_hash TEXT,
            FOREIGN KEY (run_id) REFERENCES runs(id));
        INSERT INTO runs (id, pipeline_name, started_at, status) VALUES ('old', 'Déploiement', '2026-02-01T10:00:00Z', 'success');
        INSERT INTO run_steps (run_id, node_id, status, log_output, cost_usd) VALUES ('old', 'a', 'Success', 'résultat', 0.5);";

    /// As it was just before changes were numbered.
    const SPRINT_5: &str = "
        ALTER TABLE runs ADD COLUMN pipeline_hash TEXT;
        ALTER TABLE runs ADD COLUMN pipeline_json TEXT;
        ALTER TABLE runs ADD COLUMN project_path TEXT;
        ALTER TABLE run_steps ADD COLUMN iteration_index INTEGER;
        ALTER TABLE run_steps ADD COLUMN loop_parent_id TEXT;
        ALTER TABLE run_steps ADD COLUMN step_key TEXT;
        CREATE INDEX idx_run_steps_run_id ON run_steps(run_id);
        INSERT INTO runs (id, pipeline_name, started_at, status, pipeline_hash, pipeline_json, project_path) VALUES
            ('a1', 'P', '2026-03-01T10:00:00Z', 'failed', 'h', '{\"v\":1}', '/a'),
            ('a2', 'P', '2026-03-02T10:00:00Z', 'running', 'h', '{\"v\":1}', '/a'),
            ('b1', 'P', '2026-03-03T10:00:00Z', 'success', 'h2', '{\"v\":2}', '/b');";

    #[tokio::test]
    async fn a_new_database_gets_the_latest_shape_without_a_copy() {
        let dir = Dir::new();
        let pool = db::open(&dir.0).await.unwrap();
        assert_eq!(count(&pool, "PRAGMA user_version").await, LATEST as i64);
        pool.close().await;
        db::open(&dir.0).await.unwrap().close().await;
        let copies = std::fs::read_dir(&dir.0).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().contains(".v"));
        assert_eq!(copies.count(), 0);
    }

    /// Results and logs hold whatever the steps said.
    #[cfg(unix)]
    #[tokio::test]
    async fn only_the_user_can_read_the_data_of_the_app() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Dir::new();
        std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o755)).unwrap();
        db::open(&dir.0).await.unwrap().close().await;
        assert_eq!(std::fs::metadata(&dir.0).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[tokio::test]
    async fn the_oldest_history_is_kept_apart_and_copied_first() {
        let dir = Dir::new();
        dir.with(FIRST).await;
        let pool = db::open(&dir.0).await.unwrap();
        let unsorted = db::list_runs(&pool, None, 50).await.unwrap();
        assert_eq!((unsorted.len(), unsorted[0].pipeline_name.as_str()), (1, "Déploiement"));
        assert!(db::list_runs(&pool, Some("/a"), 50).await.unwrap().is_empty());
        assert_eq!(db::get_run_steps(&pool, "old").await.unwrap()[0].log_output.as_deref(), Some("résultat"));
        // Its cost is kept, under a model that is not known
        let models = db::get_usage_stats(&pool, None, None).await.unwrap().models;
        assert_eq!((models.len(), models[0].model.as_str(), models[0].cost_usd), (1, "", 0.5));

        let copy = dir.connect("agentflow.v0.db").await;
        assert_eq!(count(&copy, "SELECT COUNT(*) FROM run_steps").await, 1);
        assert_eq!(count(&copy, "SELECT COUNT(*) FROM sqlite_master WHERE name = 'projects'").await, 0);
        copy.close().await;
        pool.close().await;
    }

    #[tokio::test]
    async fn runs_find_their_project_and_what_ran_is_kept_once() {
        let dir = Dir::new();
        dir.with(FIRST).await;
        dir.with(SPRINT_5).await;
        let pool = db::open(&dir.0).await.unwrap();
        let ids = |runs: Vec<db::RunRow>| runs.into_iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(db::list_runs(&pool, Some("/a"), 50).await.unwrap()), ["a2", "a1"]);
        assert_eq!(ids(db::list_runs(&pool, Some("/b"), 50).await.unwrap()), ["b1"]);
        assert_eq!(ids(db::list_runs(&pool, None, 50).await.unwrap()), ["old"]);
        assert_eq!(count(&pool, "SELECT COUNT(*) FROM workflow_snapshots").await, 2);
        let source = db::get_run_source(&pool, "a1").await.unwrap().unwrap();
        assert_eq!((source.pipeline_json.as_deref(), source.project_path.as_deref()), (Some("{\"v\":1}"), Some("/a")));
        assert_eq!(db::mark_interrupted_runs(&pool).await.unwrap(), ["a2"]);
        pool.close().await;
    }

    #[tokio::test]
    async fn a_failed_change_leaves_everything_as_it_was() {
        let dir = Dir::new();
        dir.with(FIRST).await;
        // In the way of the second change
        dir.with("CREATE TABLE approvals (x)").await;
        assert!(db::open(&dir.0).await.unwrap_err().contains("step 2"));
        let pool = dir.connect("agentflow.db").await;
        assert_eq!(count(&pool, "PRAGMA user_version").await, 1);
        assert_eq!(count(&pool, "SELECT COUNT(*) FROM sqlite_master WHERE name = 'projects'").await, 0);
        assert_eq!(sqlx::query("SELECT * FROM runs").fetch_all(&pool).await.unwrap()[0].get::<String, _>("id"), "old");
        pool.close().await;
    }

    #[tokio::test]
    async fn a_newer_database_is_left_alone() {
        let dir = Dir::new();
        dir.with("CREATE TABLE future (x); PRAGMA user_version = 99").await;
        assert!(db::open(&dir.0).await.unwrap_err().contains("newer version"));
    }
}
