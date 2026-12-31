use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::str::FromStr;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

use std::sync::OnceLock;

static USAGE_STATS_CACHE: OnceLock<Mutex<Option<(Instant, UsageStats)>>> = OnceLock::new();

fn usage_cache() -> &'static Mutex<Option<(Instant, UsageStats)>> {
    USAGE_STATS_CACHE.get_or_init(|| Mutex::new(None))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunRow {
    pub id: String,
    pub pipeline_name: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub status: String,
    pub trigger_input: Option<String>,
    pub resumed_from: Option<String>,
    pub failed_node_id: Option<String>,
    pub pipeline_hash: Option<String>,
}

/// What a run was started with.
#[derive(Default)]
pub struct NewRun<'a> {
    pub id: &'a str,
    pub pipeline_name: &'a str,
    pub inputs: Option<String>,
    pub resumed_from: Option<&'a str>,
    pub pipeline_hash: &'a str,
    pub pipeline_json: Option<String>,
    pub project_path: &'a str,
}

/// What is needed to start it again.
pub struct RunSource {
    pub pipeline_json: Option<String>,
    pub project_path: Option<String>,
    pub inputs: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunStepRow {
    pub id: i64,
    pub run_id: String,
    pub node_id: String,
    pub node_name: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub status: String,
    pub exit_code: Option<i32>,
    pub log_output: Option<String>,
    pub attempt: i32,
    pub cost_usd: Option<f64>,
    pub model: Option<String>,
    pub approval_state: Option<String>,
    pub instructions_hash: Option<String>,
    /// Unique place of the step in the run, loop iterations and sub-pipelines included.
    pub step_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostSummary {
    pub total_cost_usd: f64,
    pub runs: Vec<RunCost>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunCost {
    pub run_id: String,
    pub pipeline_name: String,
    pub started_at: String,
    pub cost_usd: f64,
    pub duration_secs: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageStats {
    pub total_cost_usd: f64,
    pub total_runs: u32,
    pub total_ai_steps: u32,
    pub avg_cost_per_run: f64,
    pub avg_cost_per_ai_step: f64,
    pub avg_duration_secs: Option<f64>,
    pub runs: Vec<RunCost>,
    pub top_nodes: Vec<NodeCostEntry>,
    pub top_pipelines: Vec<PipelineCostEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeCostEntry {
    pub node_name: String,
    pub node_id: String,
    pub run_id: String,
    pub pipeline_name: String,
    pub cost_usd: f64,
    pub started_at: String,
    pub duration_secs: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineCostEntry {
    pub pipeline_name: String,
    pub total_cost_usd: f64,
    pub run_count: u32,
    pub avg_cost_per_run: f64,
    pub avg_duration_secs: Option<f64>,
}

pub async fn init_pool(app: &AppHandle) -> Result<SqlitePool, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("Failed to create data dir: {}", e))?;

    let db_path = data_dir.join("agentflow.db");
    let opts = SqliteConnectOptions::from_str(&format!("sqlite:{}?mode=rwc", db_path.display()))
        .map_err(|e| format!("Invalid DB path: {}", e))?
        .create_if_missing(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(opts)
        .await
        .map_err(|e| format!("Failed to connect to DB: {}", e))?;

    run_migrations(&pool).await?;
    let interrupted = mark_interrupted_runs(&pool).await?;
    if interrupted > 0 {
        log::warn!("{} run(s) were interrupted when the app last stopped", interrupted);
    }

    // Enable WAL mode for concurrent reads during writes
    sqlx::query("PRAGMA journal_mode=WAL")
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to enable WAL mode: {}", e))?;
    sqlx::query("PRAGMA synchronous=NORMAL")
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to set synchronous mode: {}", e))?;

    Ok(pool)
}

pub(crate) async fn run_migrations(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS runs (
            id TEXT PRIMARY KEY,
            pipeline_name TEXT NOT NULL,
            started_at TEXT NOT NULL,
            finished_at TEXT,
            status TEXT NOT NULL DEFAULT 'running',
            trigger_input TEXT,
            resumed_from TEXT,
            failed_node_id TEXT,
            pipeline_hash TEXT
        )",
    )
    .execute(pool)
    .await
    .map_err(|e| format!("Migration failed (runs): {}", e))?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS run_steps (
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
        )",
    )
    .execute(pool)
    .await
    .map_err(|e| format!("Migration failed (run_steps): {}", e))?;

    // Performance indexes
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_run_steps_run_id ON run_steps(run_id)")
        .execute(pool)
        .await
        .map_err(|e| format!("Migration failed (idx_run_steps_run_id): {}", e))?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_run_steps_cache ON run_steps(instructions_hash, status)",
    )
    .execute(pool)
    .await
    .map_err(|e| format!("Migration failed (idx_run_steps_cache): {}", e))?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_run_steps_cost ON run_steps(cost_usd) WHERE cost_usd IS NOT NULL AND cost_usd > 0",
    )
    .execute(pool)
    .await
    .map_err(|e| format!("Migration failed (idx_run_steps_cost): {}", e))?;
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_runs_started_at ON runs(started_at DESC)")
        .execute(pool)
        .await
        .map_err(|e| format!("Migration failed (idx_runs_started_at): {}", e))?;
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_runs_pipeline_name ON runs(pipeline_name)")
        .execute(pool)
        .await
        .map_err(|e| format!("Migration failed (idx_runs_pipeline_name): {}", e))?;
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_runs_status ON runs(status)")
        .execute(pool)
        .await
        .map_err(|e| format!("Migration failed (idx_runs_status): {}", e))?;

    // Add loop iteration columns (safe to run on existing DBs)
    let _ = sqlx::query("ALTER TABLE run_steps ADD COLUMN iteration_index INTEGER")
        .execute(pool)
        .await;
    let _ = sqlx::query("ALTER TABLE run_steps ADD COLUMN loop_parent_id TEXT")
        .execute(pool)
        .await;
    // What a resumed run needs: which step exactly, which pipeline, which project
    for column in ["run_steps ADD COLUMN step_key", "runs ADD COLUMN pipeline_json", "runs ADD COLUMN project_path"] {
        let _ = sqlx::query(&format!("ALTER TABLE {} TEXT", column)).execute(pool).await;
    }

    Ok(())
}

// --- Run persistence ---

pub async fn insert_run(pool: &SqlitePool, run: &NewRun<'_>) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO runs (id, pipeline_name, started_at, status, trigger_input, resumed_from, pipeline_hash, pipeline_json, project_path)
         VALUES (?, ?, ?, 'running', ?, ?, ?, ?, ?)",
    )
    .bind(run.id)
    .bind(run.pipeline_name)
    .bind(chrono::Utc::now().to_rfc3339())
    .bind(&run.inputs)
    .bind(run.resumed_from)
    .bind(run.pipeline_hash)
    .bind(&run.pipeline_json)
    .bind(run.project_path)
    .execute(pool)
    .await
    .map_err(|e| format!("insert_run failed: {}", e))?;
    Ok(())
}

pub async fn get_run_source(pool: &SqlitePool, run_id: &str) -> Result<Option<RunSource>, String> {
    let row = sqlx::query("SELECT pipeline_json, project_path, trigger_input FROM runs WHERE id = ?")
        .bind(run_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("get_run_source failed: {}", e))?;
    Ok(row.map(|r| RunSource {
        pipeline_json: r.get("pipeline_json"),
        project_path: r.get("project_path"),
        inputs: r.get("trigger_input"),
    }))
}

/// A run cannot outlive the app: at startup, one still "running" was cut short.
/// Its end time is unknown, so it is left empty.
pub(crate) async fn mark_interrupted_runs(pool: &SqlitePool) -> Result<u64, String> {
    sqlx::query("UPDATE runs SET status = 'interrupted' WHERE status = 'running'")
        .execute(pool)
        .await
        .map(|done| done.rows_affected())
        .map_err(|e| format!("mark_interrupted_runs failed: {}", e))
}

pub async fn update_run_status(
    pool: &SqlitePool,
    id: &str,
    status: &str,
    failed_node_id: Option<&str>,
) -> Result<(), String> {
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "UPDATE runs SET status = ?, finished_at = ?, failed_node_id = ? WHERE id = ?",
    )
    .bind(status)
    .bind(&now)
    .bind(failed_node_id)
    .bind(id)
    .execute(pool)
    .await
    .map_err(|e| format!("update_run_status failed: {}", e))?;
    Ok(())
}

pub async fn list_runs(pool: &SqlitePool, limit: u32) -> Result<Vec<RunRow>, String> {
    let rows = sqlx::query(
        "SELECT id, pipeline_name, started_at, finished_at, status, trigger_input, resumed_from, failed_node_id, pipeline_hash
         FROM runs ORDER BY started_at DESC LIMIT ?",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("list_runs failed: {}", e))?;

    Ok(rows
        .iter()
        .map(|r| RunRow {
            id: r.get("id"),
            pipeline_name: r.get("pipeline_name"),
            started_at: r.get("started_at"),
            finished_at: r.get("finished_at"),
            status: r.get("status"),
            trigger_input: r.get("trigger_input"),
            resumed_from: r.get("resumed_from"),
            failed_node_id: r.get("failed_node_id"),
            pipeline_hash: r.get("pipeline_hash"),
        })
        .collect())
}

pub async fn get_run(pool: &SqlitePool, run_id: &str) -> Result<Option<RunRow>, String> {
    let row = sqlx::query(
        "SELECT id, pipeline_name, started_at, finished_at, status, trigger_input, resumed_from, failed_node_id, pipeline_hash
         FROM runs WHERE id = ?",
    )
    .bind(run_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("get_run failed: {}", e))?;

    Ok(row.map(|r| RunRow {
        id: r.get("id"),
        pipeline_name: r.get("pipeline_name"),
        started_at: r.get("started_at"),
        finished_at: r.get("finished_at"),
        status: r.get("status"),
        trigger_input: r.get("trigger_input"),
        resumed_from: r.get("resumed_from"),
        failed_node_id: r.get("failed_node_id"),
        pipeline_hash: r.get("pipeline_hash"),
    }))
}

// --- Step persistence ---

/// A finished step.
#[derive(Default)]
pub struct NewStep<'a> {
    pub run_id: &'a str,
    pub step_key: &'a str,
    pub node_id: &'a str,
    pub node_name: &'a str,
    pub started_at: Option<&'a str>,
    pub finished_at: Option<&'a str>,
    pub status: &'a str,
    pub attempt: u32,
    pub instructions_hash: &'a str,
    pub exit_code: Option<i32>,
    pub output: &'a str,
    /// Only what this very step spent, never the sum of the steps it contains.
    pub cost_usd: Option<f64>,
    pub model: Option<&'a str>,
    pub approval_state: Option<&'a str>,
    pub iteration_index: Option<u32>,
    pub loop_parent_id: Option<&'a str>,
}

pub async fn insert_step(pool: &SqlitePool, step: &NewStep<'_>) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO run_steps (run_id, step_key, node_id, node_name, started_at, finished_at, status, attempt, instructions_hash, exit_code, log_output, cost_usd, model, approval_state, iteration_index, loop_parent_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(step.run_id)
    .bind(step.step_key)
    .bind(step.node_id)
    .bind(step.node_name)
    .bind(step.started_at)
    .bind(step.finished_at)
    .bind(step.status)
    .bind(step.attempt)
    .bind(step.instructions_hash)
    .bind(step.exit_code)
    .bind(step.output)
    .bind(step.cost_usd)
    .bind(step.model)
    .bind(step.approval_state)
    .bind(step.iteration_index)
    .bind(step.loop_parent_id)
    .execute(pool)
    .await
    .map_err(|e| format!("insert_step failed: {}", e))?;
    Ok(())
}

pub async fn get_run_steps(pool: &SqlitePool, run_id: &str) -> Result<Vec<RunStepRow>, String> {
    let rows = sqlx::query(
        "SELECT id, run_id, node_id, node_name, started_at, finished_at, status, exit_code, log_output, attempt, cost_usd, model, approval_state, instructions_hash, step_key
         FROM run_steps WHERE run_id = ? ORDER BY id ASC",
    )
    .bind(run_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("get_run_steps failed: {}", e))?;

    Ok(rows
        .iter()
        .map(|r| RunStepRow {
            id: r.get("id"),
            run_id: r.get("run_id"),
            node_id: r.get("node_id"),
            node_name: r.get("node_name"),
            started_at: r.get("started_at"),
            finished_at: r.get("finished_at"),
            status: r.get("status"),
            exit_code: r.get("exit_code"),
            log_output: r.get("log_output"),
            attempt: r.get("attempt"),
            cost_usd: r.get("cost_usd"),
            model: r.get("model"),
            approval_state: r.get("approval_state"),
            instructions_hash: r.get("instructions_hash"),
            step_key: r.get("step_key"),
        })
        .collect())
}

// --- Duration helper ---

fn compute_duration_secs(started_at: &str, finished_at: Option<&str>) -> Option<f64> {
    let finished = finished_at?;
    let start = chrono::DateTime::parse_from_rfc3339(started_at).ok()?;
    let end = chrono::DateTime::parse_from_rfc3339(finished).ok()?;
    let dur = (end - start).num_milliseconds() as f64 / 1000.0;
    if dur >= 0.0 { Some(dur) } else { None }
}

// --- Cost queries ---

#[allow(dead_code)]
pub async fn get_run_cost(pool: &SqlitePool, run_id: &str) -> Result<f64, String> {
    let row = sqlx::query("SELECT COALESCE(SUM(cost_usd), 0.0) as total FROM run_steps WHERE run_id = ?")
        .bind(run_id)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("get_run_cost failed: {}", e))?;
    Ok(row.get::<f64, _>("total"))
}

pub async fn get_cost_summary(pool: &SqlitePool) -> Result<CostSummary, String> {
    let total_row = sqlx::query("SELECT COALESCE(SUM(cost_usd), 0.0) as total FROM run_steps")
        .fetch_one(pool)
        .await
        .map_err(|e| format!("get_cost_summary total failed: {}", e))?;
    let total_cost_usd: f64 = total_row.get("total");

    let run_rows = sqlx::query(
        "SELECT r.id as run_id, r.pipeline_name, r.started_at, r.finished_at,
                COALESCE(SUM(s.cost_usd), 0.0) as cost_usd
         FROM runs r LEFT JOIN run_steps s ON r.id = s.run_id
         GROUP BY r.id ORDER BY r.started_at DESC LIMIT 100",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("get_cost_summary runs failed: {}", e))?;

    let runs = run_rows
        .iter()
        .map(|r| {
            let started: String = r.get("started_at");
            let finished: Option<String> = r.get("finished_at");
            let duration_secs = compute_duration_secs(&started, finished.as_deref());
            RunCost {
                run_id: r.get("run_id"),
                pipeline_name: r.get("pipeline_name"),
                started_at: started,
                cost_usd: r.get("cost_usd"),
                duration_secs,
            }
        })
        .collect();

    Ok(CostSummary {
        total_cost_usd,
        runs,
    })
}

pub fn invalidate_usage_stats_cache() {
    if let Ok(mut guard) = usage_cache().lock() {
        *guard = None;
    }
}

pub async fn get_usage_stats(pool: &SqlitePool) -> Result<UsageStats, String> {
    // Check cache first (30-second TTL)
    if let Ok(guard) = usage_cache().lock() {
        if let Some((cached_at, ref stats)) = *guard {
            if cached_at.elapsed() < Duration::from_secs(30) {
                return Ok(stats.clone());
            }
        }
    }

    // Consolidated scalar query: total cost, total runs, total AI steps, avg duration (4 queries → 1)
    let stats_row = sqlx::query(
        "SELECT
            (SELECT COALESCE(SUM(cost_usd), 0.0) FROM run_steps) as total_cost,
            (SELECT COUNT(*) FROM runs) as total_runs,
            (SELECT COUNT(*) FROM run_steps WHERE cost_usd IS NOT NULL AND cost_usd > 0) as total_ai_steps,
            (SELECT AVG((julianday(finished_at) - julianday(started_at)) * 86400)
             FROM runs WHERE finished_at IS NOT NULL) as avg_dur",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| format!("get_usage_stats stats failed: {}", e))?;

    let total_cost_usd: f64 = stats_row.get("total_cost");
    let total_runs: u32 = stats_row.get::<i32, _>("total_runs") as u32;
    let total_ai_steps: u32 = stats_row.get::<i32, _>("total_ai_steps") as u32;
    let avg_duration_secs: Option<f64> = stats_row.get("avg_dur");

    let avg_cost_per_run = if total_runs > 0 {
        total_cost_usd / total_runs as f64
    } else {
        0.0
    };
    let avg_cost_per_ai_step = if total_ai_steps > 0 {
        total_cost_usd / total_ai_steps as f64
    } else {
        0.0
    };

    // 5. Runs list
    let run_rows = sqlx::query(
        "SELECT r.id as run_id, r.pipeline_name, r.started_at, r.finished_at,
                COALESCE(SUM(s.cost_usd), 0.0) as cost_usd
         FROM runs r LEFT JOIN run_steps s ON r.id = s.run_id
         GROUP BY r.id ORDER BY r.started_at DESC LIMIT 100",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("get_usage_stats runs failed: {}", e))?;

    let runs: Vec<RunCost> = run_rows
        .iter()
        .map(|r| {
            let started: String = r.get("started_at");
            let finished: Option<String> = r.get("finished_at");
            let duration_secs = compute_duration_secs(&started, finished.as_deref());
            RunCost {
                run_id: r.get("run_id"),
                pipeline_name: r.get("pipeline_name"),
                started_at: started,
                cost_usd: r.get("cost_usd"),
                duration_secs,
            }
        })
        .collect();

    // 6. Top nodes (top 10 most expensive single executions)
    let node_rows = sqlx::query(
        "SELECT s.node_name, s.node_id, s.run_id, r.pipeline_name, s.cost_usd,
                s.started_at, s.finished_at
         FROM run_steps s JOIN runs r ON s.run_id = r.id
         WHERE s.cost_usd IS NOT NULL AND s.cost_usd > 0
         ORDER BY s.cost_usd DESC LIMIT 10",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("get_usage_stats top nodes failed: {}", e))?;

    let top_nodes: Vec<NodeCostEntry> = node_rows
        .iter()
        .map(|r| {
            let started: Option<String> = r.get("started_at");
            let finished: Option<String> = r.get("finished_at");
            let duration_secs =
                compute_duration_secs(started.as_deref().unwrap_or(""), finished.as_deref());
            NodeCostEntry {
                node_name: r.get::<Option<String>, _>("node_name").unwrap_or_default(),
                node_id: r.get("node_id"),
                run_id: r.get("run_id"),
                pipeline_name: r.get("pipeline_name"),
                cost_usd: r.get("cost_usd"),
                started_at: started.unwrap_or_default(),
                duration_secs,
            }
        })
        .collect();

    // 7. Top pipelines (most expensive by total spend)
    let pipeline_rows = sqlx::query(
        "SELECT r.pipeline_name,
                COALESCE(SUM(s.cost_usd), 0.0) as total_cost_usd,
                COUNT(DISTINCT r.id) as run_count,
                AVG(CASE WHEN r.finished_at IS NOT NULL
                    THEN (julianday(r.finished_at) - julianday(r.started_at)) * 86400
                    ELSE NULL END) as avg_dur
         FROM runs r LEFT JOIN run_steps s ON r.id = s.run_id
         GROUP BY r.pipeline_name
         HAVING total_cost_usd > 0
         ORDER BY total_cost_usd DESC LIMIT 10",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("get_usage_stats top pipelines failed: {}", e))?;

    let top_pipelines: Vec<PipelineCostEntry> = pipeline_rows
        .iter()
        .map(|r| {
            let total: f64 = r.get("total_cost_usd");
            let count: i32 = r.get("run_count");
            PipelineCostEntry {
                pipeline_name: r.get("pipeline_name"),
                total_cost_usd: total,
                run_count: count as u32,
                avg_cost_per_run: if count > 0 {
                    total / count as f64
                } else {
                    0.0
                },
                avg_duration_secs: r.get("avg_dur"),
            }
        })
        .collect();

    let stats = UsageStats {
        total_cost_usd,
        total_runs,
        total_ai_steps,
        avg_cost_per_run,
        avg_cost_per_ai_step,
        avg_duration_secs,
        runs,
        top_nodes,
        top_pipelines,
    };

    // Cache the result
    if let Ok(mut guard) = usage_cache().lock() {
        *guard = Some((Instant::now(), stats.clone()));
    }

    Ok(stats)
}

/// Output of the latest successful step that was given exactly the same thing to do.
pub async fn find_cached_step(pool: &SqlitePool, hash: &str) -> Result<Option<String>, String> {
    sqlx::query_scalar(
        "SELECT log_output FROM run_steps
         WHERE instructions_hash = ? AND status = 'Success' AND log_output IS NOT NULL
         ORDER BY id DESC LIMIT 1",
    )
    .bind(hash)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("find_cached_step failed: {}", e))
}

pub async fn get_avg_ai_step_cost(pool: &SqlitePool) -> Result<Option<f64>, String> {
    let row = sqlx::query(
        "SELECT AVG(cost_usd) as avg_cost FROM run_steps WHERE cost_usd IS NOT NULL AND cost_usd > 0",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| format!("get_avg_ai_step_cost failed: {}", e))?;
    Ok(row.get::<Option<f64>, _>("avg_cost"))
}
