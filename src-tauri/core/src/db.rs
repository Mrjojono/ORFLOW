use crate::how::How;
use crate::migrations;
use crate::pipelines::Sample;
use crate::process::{Tokens, Used};
use crate::tasks::TaskRef;
use crate::text::plain;
use crate::watch::FileChanges;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::sqlite::{SqliteJournalMode, SqliteSynchronous};
use sqlx::{AssertSqlSafe, Row, SqlitePool};
use std::collections::BTreeMap;
use std::path::Path;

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
    /// Name of that step.
    pub failed_step: Option<String>,
    /// Steps that ended, how many failed, and what they cost.
    pub steps: i64,
    pub failed_steps: i64,
    pub cost_usd: f64,
    pub how: How,
    /// None: made before projects were recorded.
    pub project_path: Option<String>,
    /// The task it works on.
    pub task: Option<TaskRef>,
}

/// What a run was started with.
#[derive(Default)]
pub struct NewRun<'a> {
    pub id: &'a str,
    pub pipeline_name: &'a str,
    pub inputs: Option<String>,
    pub resumed_from: Option<&'a str>,
    pub pipeline_hash: &'a str,
    pub pipeline_json: &'a str,
    pub project_path: &'a str,
    pub how: How,
}

/// What is needed to start it again.
pub struct RunSource {
    pub pipeline_json: Option<String>,
    pub project_path: Option<String>,
    pub inputs: Option<String>,
    pub how: How,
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
    pub tokens: Option<Tokens>,
    pub results: BTreeMap<String, String>,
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
    pub models: Vec<ModelCost>,
    /// Empty when a single one was asked for.
    pub projects: Vec<ProjectCost>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelCost {
    /// Empty: it was not recorded.
    pub model: String,
    /// What is known of it.
    pub cost_usd: f64,
    /// How many times its cost is not known.
    pub unknown: i64,
    pub tokens: Tokens,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectCost {
    /// None: runs made before projects were recorded.
    pub project_path: Option<String>,
    pub cost_usd: f64,
    pub runs: i64,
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
    pub project_path: Option<String>,
    pub total_cost_usd: f64,
    pub run_count: u32,
    pub avg_cost_per_run: f64,
    pub avg_duration_secs: Option<f64>,
}

/// Open the database of the app, created if needed and brought up to date.
pub async fn open(data_dir: &Path) -> Result<SqlitePool, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("Failed to create data dir: {}", e))?;
    // Results and logs hold whatever the steps said: not for the other users of the computer
    #[cfg(unix)]
    if let Err(e) = std::fs::set_permissions(data_dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)) {
        log::warn!("{} may be readable by the other users of this computer: {}", data_dir.display(), e);
    }
    let opts = SqliteConnectOptions::new()
        .filename(data_dir.join("agentflow.db"))
        .create_if_missing(true)
        // Reading goes on while something is written
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(opts)
        .await
        .map_err(|e| format!("Failed to connect to DB: {}", e))?;

    migrations::run(&pool, data_dir).await?;
    Ok(pool)
}

// --- Run persistence ---

pub async fn insert_run(pool: &SqlitePool, run: &NewRun<'_>) -> Result<(), String> {
    record_run(pool, run).await.map_err(|e| format!("insert_run failed: {}", e))
}

async fn record_run(pool: &SqlitePool, run: &NewRun<'_>) -> Result<(), sqlx::Error> {
    let now = chrono::Utc::now().to_rfc3339();
    let mut all = pool.begin().await?;
    if !run.project_path.is_empty() {
        sqlx::query("INSERT OR IGNORE INTO projects (path, created_at) VALUES (?, ?)")
            .bind(run.project_path)
            .bind(&now)
            .execute(&mut *all)
            .await?;
    }
    if !run.pipeline_json.is_empty() {
        sqlx::query("INSERT OR IGNORE INTO workflow_snapshots (hash, content_json) VALUES (?, ?)")
            .bind(run.pipeline_hash)
            .bind(run.pipeline_json)
            .execute(&mut *all)
            .await?;
    }
    sqlx::query(
        "INSERT INTO runs (id, pipeline_name, started_at, status, trigger_input, resumed_from, snapshot_hash, how_json, project_id, task_id)
         VALUES (?, ?, ?, 'queued', ?, ?, ?, ?, (SELECT id FROM projects WHERE path = ?), (SELECT id FROM tasks WHERE id = ?))",
    )
    .bind(run.id)
    .bind(run.pipeline_name)
    .bind(&now)
    .bind(&run.inputs)
    .bind(run.resumed_from)
    .bind((!run.pipeline_json.is_empty()).then_some(run.pipeline_hash))
    .bind((run.how != How::default()).then(|| serde_json::json!(run.how).to_string()))
    .bind(run.project_path)
    .bind(run.how.task)
    .execute(&mut *all)
    .await?;
    all.commit().await
}

/// Its turn has come. Returns its start time.
pub async fn start_run(pool: &SqlitePool, run_id: &str) -> Result<String, String> {
    let now = chrono::Utc::now().to_rfc3339();
    let started = sqlx::query("UPDATE runs SET status = 'running', started_at = ? WHERE id = ?");
    started.bind(&now).bind(run_id).execute(pool).await.map_err(|e| format!("start_run failed: {}", e))?;
    Ok(now)
}

pub async fn get_run_source(pool: &SqlitePool, run_id: &str) -> Result<Option<RunSource>, String> {
    let row = sqlx::query(
        "SELECT s.content_json, p.path, r.trigger_input, r.how_json FROM runs r
         LEFT JOIN workflow_snapshots s ON s.hash = r.snapshot_hash
         LEFT JOIN projects p ON p.id = r.project_id WHERE r.id = ?",
    )
    .bind(run_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("get_run_source failed: {}", e))?;
    Ok(row.map(|r| RunSource {
        pipeline_json: r.get("content_json"),
        project_path: r.get("path"),
        inputs: r.get("trigger_input"),
        how: read_how(&r),
    }))
}

fn read_how(row: &sqlx::sqlite::SqliteRow) -> How {
    let json: Option<String> = row.get("how_json");
    json.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default()
}

/// No run ever has the number 0: a project that never ran anything has an empty history.
async fn project_id(pool: &SqlitePool, path: &str) -> Result<i64, String> {
    let id = sqlx::query_scalar("SELECT id FROM projects WHERE path = ?").bind(path).fetch_optional(pool).await;
    Ok(id.map_err(|e| format!("project_id failed: {}", e))?.unwrap_or(0))
}

/// A run cannot outlive the app: at startup, one still "running" was cut short, and one still
/// waiting never started. Their end time is unknown, so it is left empty. Returns their ids.
pub async fn mark_interrupted_runs(pool: &SqlitePool) -> Result<Vec<String>, String> {
    sqlx::query_scalar("UPDATE runs SET status = 'interrupted' WHERE status IN ('running', 'queued') RETURNING id")
        .fetch_all(pool)
        .await
        .map_err(|e| format!("mark_interrupted_runs failed: {}", e))
}

/// Forget what the steps of old runs gave. When they ran and what they cost stay.
/// Returns the runs concerned.
pub async fn forget_results(pool: &SqlitePool, before: &str) -> Result<Vec<String>, String> {
    let failed = |e| format!("forget_results failed: {}", e);
    let old = "SELECT id FROM runs WHERE started_at < ? AND status NOT IN ('running', 'queued')";
    let ids = sqlx::query_scalar(old).bind(before).fetch_all(pool).await.map_err(failed)?;
    let done = sqlx::query(
        "UPDATE run_steps SET log_output = NULL, results_json = NULL WHERE log_output IS NOT NULL AND run_id IN
         (SELECT id FROM runs WHERE started_at < ? AND status NOT IN ('running', 'queued'))",
    );
    done.bind(before).execute(pool).await.map_err(failed)?;
    Ok(ids)
}

/// Give the room of what was deleted back to the disk, if it is worth it. Nothing else can
/// use the database meanwhile.
pub async fn compact(pool: &SqlitePool) -> Result<(), String> {
    let failed = |e| format!("compact failed: {}", e);
    let count = |what| sqlx::query_scalar::<_, i64>(what).fetch_one(pool);
    let free = count("PRAGMA freelist_count").await.map_err(failed)?;
    let all = count("PRAGMA page_count").await.map_err(failed)?;
    if free > 0 && free * 5 > all {
        sqlx::query("VACUUM").execute(pool).await.map_err(failed)?;
    }
    Ok(())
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

const RUN_COLUMNS: &str = "id, pipeline_name, started_at, finished_at, status, trigger_input, resumed_from, failed_node_id, how_json, task_id,
    (SELECT title FROM tasks WHERE id = runs.task_id) AS task_title,
    (SELECT path FROM projects WHERE id = runs.project_id) AS project_path,
    (SELECT node_name FROM run_steps WHERE run_id = runs.id AND node_id = runs.failed_node_id LIMIT 1) AS failed_step,
    (SELECT COUNT(DISTINCT node_id) FROM run_steps WHERE run_id = runs.id) AS steps,
    (SELECT COUNT(DISTINCT node_id) FROM run_steps WHERE run_id = runs.id AND status = 'Failed') AS failed_steps,
    (SELECT COALESCE(SUM(cost_usd), 0.0) FROM run_steps WHERE run_id = runs.id) AS cost_usd";

fn run_row(r: &sqlx::sqlite::SqliteRow) -> RunRow {
    RunRow {
        id: r.get("id"),
        pipeline_name: r.get("pipeline_name"),
        started_at: r.get("started_at"),
        finished_at: r.get("finished_at"),
        status: r.get("status"),
        trigger_input: r.get("trigger_input"),
        resumed_from: r.get("resumed_from"),
        failed_node_id: r.get("failed_node_id"),
        failed_step: r.get("failed_step"),
        steps: r.get("steps"),
        failed_steps: r.get("failed_steps"),
        cost_usd: r.get("cost_usd"),
        how: read_how(r),
        project_path: r.get("project_path"),
        task: r.get::<Option<i64>, _>("task_id").map(|id| TaskRef { id, title: r.get("task_title") }),
    }
}

/// The runs asked for a task, the latest first.
pub async fn list_task_runs(pool: &SqlitePool, task: i64) -> Result<Vec<RunRow>, String> {
    let query = format!("SELECT {} FROM runs WHERE task_id = ? ORDER BY started_at DESC", RUN_COLUMNS);
    let rows = sqlx::query(AssertSqlSafe(query)).bind(task).fetch_all(pool).await;
    Ok(rows.map_err(|e| format!("list_task_runs failed: {}", e))?.iter().map(run_row).collect())
}

/// The latest runs of a project. `None`: those made before projects were recorded.
pub async fn list_runs(pool: &SqlitePool, project_path: Option<&str>, limit: u32) -> Result<Vec<RunRow>, String> {
    let project = match project_path {
        Some(path) => Some(project_id(pool, path).await?),
        None => None,
    };
    let query = format!("SELECT {} FROM runs WHERE project_id IS ? ORDER BY started_at DESC LIMIT ?", RUN_COLUMNS);
    let rows = sqlx::query(AssertSqlSafe(query)).bind(project).bind(limit).fetch_all(pool).await;
    Ok(rows.map_err(|e| format!("list_runs failed: {}", e))?.iter().map(run_row).collect())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Whose {
    #[default]
    All,
    Project(String),
    /// Made before projects were recorded.
    Unsorted,
}

/// Which runs of the history to show.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RunFilter {
    pub whose: Whose,
    /// Words of the name of the pipeline, or a piece of the id of the run.
    pub text: String,
    /// Empty: all of them.
    pub statuses: Vec<String>,
    /// `user`, `schedule` or `files`.
    pub by: Option<String>,
    pub since: Option<String>,
    /// The last one already shown: when it started, and its id.
    pub after: Option<(String, String)>,
}

#[derive(Debug, Serialize)]
pub struct RunPage {
    pub runs: Vec<RunRow>,
    /// All those that match, shown or not.
    pub total: i64,
}

/// Look in the whole history, the latest first. New runs do not move the pages: each one
/// starts after a given run, not at a position.
pub async fn search_runs(pool: &SqlitePool, filter: &RunFilter, limit: u32) -> Result<RunPage, String> {
    let failed = |e: sqlx::Error| format!("search_runs failed: {}", e);
    let (whose, project) = match &filter.whose {
        Whose::All => ("?1 IS NULL", None),
        Whose::Project(path) => ("project_id = ?1", Some(project_id(pool, path).await?)),
        Whose::Unsorted => ("project_id IS ?1", None),
    };
    // SQLite does not know that é is an e: names are compared here. There are few of them.
    let words: Vec<String> = plain(&filter.text).split_whitespace().map(String::from).collect();
    let mut names = Vec::new();
    if !words.is_empty() {
        let query = format!("SELECT DISTINCT pipeline_name FROM runs WHERE {}", whose);
        let all: Vec<String> = sqlx::query_scalar(AssertSqlSafe(query)).bind(project).fetch_all(pool).await.map_err(failed)?;
        names.extend(all.into_iter().filter(|name| {
            let name = plain(name);
            words.iter().all(|word| name.contains(word))
        }));
    }
    let matching = format!(
        "{} AND (?2 = '' OR instr(id, ?2) > 0 OR pipeline_name IN (SELECT value FROM json_each(?3)))
         AND (?4 = '[]' OR status IN (SELECT value FROM json_each(?4)))
         AND (?5 IS NULL OR COALESCE(json_extract(how_json, '$.by'), 'user') = ?5)
         AND (?6 IS NULL OR started_at >= ?6)",
        whose
    );
    let (names, statuses) = (serde_json::json!(names).to_string(), serde_json::json!(filter.statuses).to_string());
    let count = format!("SELECT COUNT(*) FROM runs WHERE {}", matching);
    let total = sqlx::query_scalar(AssertSqlSafe(count));
    let total = total.bind(project).bind(filter.text.trim()).bind(&names).bind(&statuses).bind(&filter.by).bind(&filter.since);
    let total = total.fetch_one(pool).await.map_err(failed)?;

    let (at, id) = filter.after.clone().unzip();
    let page = format!(
        "SELECT {} FROM runs WHERE {} AND (?7 IS NULL OR (started_at, id) < (?7, ?8)) ORDER BY started_at DESC, id DESC LIMIT ?9",
        RUN_COLUMNS, matching
    );
    let page = sqlx::query(AssertSqlSafe(page));
    let page = page.bind(project).bind(filter.text.trim()).bind(&names).bind(&statuses).bind(&filter.by).bind(&filter.since);
    let rows = page.bind(at).bind(id).bind(limit).fetch_all(pool).await.map_err(failed)?;
    Ok(RunPage { runs: rows.iter().map(run_row).collect(), total })
}

pub async fn set_run_files(pool: &SqlitePool, run_id: &str, files: &FileChanges) -> Result<(), String> {
    let query = sqlx::query("UPDATE runs SET files_json = ? WHERE id = ?");
    let done = query.bind(serde_json::json!(files).to_string()).bind(run_id).execute(pool).await;
    done.map(drop).map_err(|e| format!("set_run_files failed: {}", e))
}

/// None: it is not known.
pub async fn get_run_files(pool: &SqlitePool, run_id: &str) -> Result<Option<FileChanges>, String> {
    let json: Option<Option<String>> = sqlx::query_scalar("SELECT files_json FROM runs WHERE id = ?")
        .bind(run_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("get_run_files failed: {}", e))?;
    Ok(json.flatten().and_then(|json| serde_json::from_str(&json).ok()))
}

// --- Budgets ---

/// What can be spent in a month, and what was.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Budget {
    /// None: all projects together.
    pub project_path: Option<String>,
    pub limit_usd: f64,
    pub spent_usd: f64,
}

/// None: no limit for this project.
pub async fn set_budget(pool: &SqlitePool, project_path: &str, limit: Option<f64>) -> Result<(), String> {
    if limit.is_some_and(|l| !l.is_finite() || l <= 0.0) {
        return Err("A budget is an amount above zero".into());
    }
    let id = project_id(pool, project_path).await?;
    let done = sqlx::query("UPDATE projects SET month_budget_usd = ? WHERE id = ?").bind(limit).bind(id).execute(pool).await;
    done.map(drop).map_err(|e| format!("set_budget failed: {}", e))
}

/// Every budget, with what the runs started since then have cost.
pub async fn list_budgets(pool: &SqlitePool, all: Option<f64>, since: &str) -> Result<Vec<Budget>, String> {
    let failed = |e: sqlx::Error| format!("list_budgets failed: {}", e);
    let mut budgets = Vec::new();
    if let Some(limit_usd) = all {
        let spent = "SELECT COALESCE(SUM(cost_usd), 0.0) FROM run_steps WHERE run_id IN (SELECT id FROM runs WHERE started_at >= ?)";
        let spent_usd = sqlx::query_scalar(spent).bind(since).fetch_one(pool).await.map_err(failed)?;
        budgets.push(Budget { project_path: None, limit_usd, spent_usd });
    }
    let rows = sqlx::query(
        "SELECT path, month_budget_usd, (SELECT COALESCE(SUM(cost_usd), 0.0) FROM run_steps WHERE run_id IN
            (SELECT id FROM runs WHERE project_id = projects.id AND started_at >= ?)) AS spent
         FROM projects WHERE month_budget_usd IS NOT NULL ORDER BY path",
    );
    let rows = rows.bind(since).fetch_all(pool).await.map_err(failed)?;
    budgets.extend(rows.iter().map(|r| Budget { project_path: r.get("path"), limit_usd: r.get("month_budget_usd"), spent_usd: r.get("spent") }));
    Ok(budgets)
}

/// When this month started, where the user is.
pub fn month_start() -> String {
    use chrono::{Datelike, Local, NaiveTime};
    let now = Local::now();
    let first = now.date_naive().with_day(1).unwrap_or(now.date_naive()).and_time(NaiveTime::MIN);
    let first = first.and_local_timezone(Local).earliest().unwrap_or(now);
    first.with_timezone(&Utc).to_rfc3339()
}

pub async fn get_run(pool: &SqlitePool, run_id: &str) -> Result<Option<RunRow>, String> {
    let query = format!("SELECT {} FROM runs WHERE id = ?", RUN_COLUMNS);
    let row = sqlx::query(AssertSqlSafe(query)).bind(run_id).fetch_optional(pool).await;
    Ok(row.map_err(|e| format!("get_run failed: {}", e))?.as_ref().map(run_row))
}

/// Kept in the file of the pipeline, which git may follow.
const MAX_SAMPLE: usize = 100_000;

/// The last result a step gave in a run.
pub async fn get_step_result(pool: &SqlitePool, run_id: &str, node_id: &str) -> Result<Sample, String> {
    let row = sqlx::query(
        "SELECT log_output, results_json FROM run_steps
         WHERE run_id = ? AND node_id = ? AND status = 'Success' AND log_output IS NOT NULL ORDER BY id DESC LIMIT 1",
    );
    let row = row.bind(run_id).bind(node_id).fetch_optional(pool).await.map_err(|e| format!("get_step_result failed: {}", e))?;
    let row = row.ok_or("This step has no result in this run")?;
    let sample = Sample { output: row.get("log_output"), results: read_results(row.get("results_json")) };
    if sample.output.len() + sample.results.values().map(String::len).sum::<usize>() > MAX_SAMPLE {
        return Err("This result is too long to be kept in the file of the pipeline".into());
    }
    Ok(sample)
}

// --- Pipelines that start by themselves ---

#[derive(Debug, Clone, PartialEq)]
pub struct TriggerRow {
    pub project_path: String,
    pub pipeline_id: String,
    /// Times up to this one were dealt with.
    pub checked_at: DateTime<Utc>,
    pub last_run_at: Option<DateTime<Utc>>,
}

pub async fn list_triggers(pool: &SqlitePool) -> Result<Vec<TriggerRow>, String> {
    let rows = sqlx::query(
        "SELECT p.path, t.pipeline_id, t.checked_at, t.last_run_at FROM triggers t JOIN projects p ON p.id = t.project_id
         ORDER BY p.path, t.pipeline_id",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("list_triggers failed: {}", e))?;
    let time = |text: String| DateTime::parse_from_rfc3339(&text).ok().map(|t| t.with_timezone(&Utc));
    Ok(rows
        .iter()
        .map(|r| TriggerRow {
            project_path: r.get("path"),
            pipeline_id: r.get("pipeline_id"),
            checked_at: time(r.get("checked_at")).unwrap_or_else(Utc::now),
            last_run_at: r.get::<Option<String>, _>("last_run_at").and_then(time),
        })
        .collect())
}

pub async fn save_trigger(pool: &SqlitePool, trigger: &TriggerRow) -> Result<(), String> {
    let failed = |e| format!("save_trigger failed: {}", e);
    let project = sqlx::query("INSERT OR IGNORE INTO projects (path, created_at) VALUES (?, ?)");
    project.bind(&trigger.project_path).bind(Utc::now().to_rfc3339()).execute(pool).await.map_err(failed)?;
    sqlx::query(
        "INSERT INTO triggers (project_id, pipeline_id, checked_at, last_run_at)
         VALUES ((SELECT id FROM projects WHERE path = ?), ?, ?, ?)
         ON CONFLICT DO UPDATE SET checked_at = excluded.checked_at, last_run_at = excluded.last_run_at",
    )
    .bind(&trigger.project_path)
    .bind(&trigger.pipeline_id)
    .bind(trigger.checked_at.to_rfc3339())
    .bind(trigger.last_run_at.map(|t| t.to_rfc3339()))
    .execute(pool)
    .await
    .map_err(failed)?;
    Ok(())
}

pub async fn delete_trigger(pool: &SqlitePool, project_path: &str, pipeline_id: &str) -> Result<(), String> {
    sqlx::query("DELETE FROM triggers WHERE pipeline_id = ? AND project_id = (SELECT id FROM projects WHERE path = ?)")
        .bind(pipeline_id)
        .bind(project_path)
        .execute(pool)
        .await
        .map_err(|e| format!("delete_trigger failed: {}", e))?;
    Ok(())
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
    pub tokens: Option<Tokens>,
    pub results: Option<&'a BTreeMap<String, String>>,
    pub model: Option<&'a str>,
    /// Its cost and tokens again, for each model that worked.
    pub models: &'a [Used],
    pub approval_state: Option<&'a str>,
    pub iteration_index: Option<u32>,
    pub loop_parent_id: Option<&'a str>,
}

pub async fn insert_step(pool: &SqlitePool, step: &NewStep<'_>) -> Result<(), String> {
    let failed = |e| format!("insert_step failed: {}", e);
    let mut all = pool.begin().await.map_err(failed)?;
    sqlx::query(
        "INSERT INTO run_steps (run_id, step_key, node_id, node_name, started_at, finished_at, status, attempt, instructions_hash, exit_code, log_output, cost_usd, model, approval_state, iteration_index, loop_parent_id, input_tokens, output_tokens, results_json)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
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
    .bind(step.tokens.map(|t| t.input))
    .bind(step.tokens.map(|t| t.output))
    .bind(step.results.filter(|r| !r.is_empty()).map(|r| serde_json::json!(r).to_string()))
    .execute(&mut *all)
    .await
    .map_err(failed)?;
    for used in step.models {
        sqlx::query("INSERT INTO model_costs (run_id, model, cost_usd, input_tokens, output_tokens) VALUES (?, ?, ?, ?, ?)")
            .bind(step.run_id)
            .bind(&used.model)
            .bind(used.cost_usd)
            .bind(used.tokens.input)
            .bind(used.tokens.output)
            .execute(&mut *all)
            .await
            .map_err(failed)?;
    }
    all.commit().await.map_err(failed)
}

pub async fn get_run_steps(pool: &SqlitePool, run_id: &str) -> Result<Vec<RunStepRow>, String> {
    let rows = sqlx::query(
        "SELECT id, run_id, node_id, node_name, started_at, finished_at, status, exit_code, log_output, attempt, cost_usd, model, approval_state, instructions_hash, step_key,
                input_tokens, output_tokens, results_json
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
            tokens: Option::zip(r.get("input_tokens"), r.get("output_tokens")).map(|(input, output)| Tokens { input, output }),
            results: read_results(r.get("results_json")),
        })
        .collect())
}

// --- Questions ---

#[derive(Debug, Clone, Serialize)]
pub struct ApprovalRow {
    pub node_name: String,
    pub reason: Option<String>,
    pub command: Option<String>,
    pub requested_at: String,
    pub decided_at: Option<String>,
    /// `approved`, `rejected`, `no answer`. None: the run stopped before an answer.
    pub decision: Option<String>,
    pub comment: Option<String>,
}

/// A question is asked. Returns its number, for `close_approval`.
pub async fn open_approval(
    pool: &SqlitePool,
    run_id: &str,
    node: (&str, &str),
    reason: Option<&str>,
    command: Option<&str>,
) -> Result<i64, String> {
    sqlx::query("INSERT INTO approvals (run_id, node_id, node_name, reason, command, requested_at) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(run_id)
        .bind(node.0)
        .bind(node.1)
        .bind(reason)
        .bind(command)
        .bind(chrono::Utc::now().to_rfc3339())
        .execute(pool)
        .await
        .map(|done| done.last_insert_rowid())
        .map_err(|e| format!("open_approval failed: {}", e))
}

pub async fn close_approval(pool: &SqlitePool, id: i64, decision: &str, comment: Option<&str>) -> Result<(), String> {
    sqlx::query("UPDATE approvals SET decided_at = ?, decision = ?, comment = ? WHERE id = ?")
        .bind(chrono::Utc::now().to_rfc3339())
        .bind(decision)
        .bind(comment)
        .bind(id)
        .execute(pool)
        .await
        .map(drop)
        .map_err(|e| format!("close_approval failed: {}", e))
}

pub async fn get_approvals(pool: &SqlitePool, run_id: &str) -> Result<Vec<ApprovalRow>, String> {
    let rows = sqlx::query("SELECT * FROM approvals WHERE run_id = ? ORDER BY id").bind(run_id).fetch_all(pool).await;
    let row = |r: &sqlx::sqlite::SqliteRow| ApprovalRow {
        node_name: r.get("node_name"),
        reason: r.get("reason"),
        command: r.get("command"),
        requested_at: r.get("requested_at"),
        decided_at: r.get("decided_at"),
        decision: r.get("decision"),
        comment: r.get("comment"),
    };
    Ok(rows.map_err(|e| format!("get_approvals failed: {}", e))?.iter().map(row).collect())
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

/// What a project has cost, by the runs started since then. `None`: all projects, from the start.
pub async fn get_usage_stats(pool: &SqlitePool, project_path: Option<&str>, since: Option<&str>) -> Result<UsageStats, String> {
    let project = match project_path {
        Some(path) => Some(project_id(pool, path).await?),
        None => None,
    };
    let stats_row = sqlx::query(
        "WITH chosen AS (SELECT id, started_at, finished_at FROM runs
                         WHERE (?1 IS NULL OR project_id = ?1) AND (?2 IS NULL OR started_at >= ?2)),
              costs AS (SELECT cost_usd FROM run_steps WHERE run_id IN (SELECT id FROM chosen))
         SELECT
            (SELECT COALESCE(SUM(cost_usd), 0.0) FROM costs) as total_cost,
            (SELECT COUNT(*) FROM chosen) as total_runs,
            (SELECT COUNT(*) FROM costs WHERE cost_usd > 0) as total_ai_steps,
            (SELECT AVG((julianday(finished_at) - julianday(started_at)) * 86400)
             FROM chosen WHERE finished_at IS NOT NULL) as avg_dur",
    )
    .bind(project)
    .bind(since)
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

    // Runs list
    let run_rows = sqlx::query(
        "SELECT r.id as run_id, r.pipeline_name, r.started_at, r.finished_at,
                COALESCE(SUM(s.cost_usd), 0.0) as cost_usd
         FROM runs r LEFT JOIN run_steps s ON r.id = s.run_id
         WHERE (?1 IS NULL OR r.project_id = ?1) AND (?2 IS NULL OR r.started_at >= ?2)
         GROUP BY r.id ORDER BY r.started_at DESC LIMIT 100",
    )
    .bind(project)
    .bind(since)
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

    // Top nodes (top 10 most expensive single executions)
    let node_rows = sqlx::query(
        "SELECT s.node_name, s.node_id, s.run_id, r.pipeline_name, s.cost_usd,
                s.started_at, s.finished_at
         FROM run_steps s JOIN runs r ON s.run_id = r.id
         WHERE s.cost_usd > 0 AND (?1 IS NULL OR r.project_id = ?1) AND (?2 IS NULL OR r.started_at >= ?2)
         ORDER BY s.cost_usd DESC LIMIT 10",
    )
    .bind(project)
    .bind(since)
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

    // Top pipelines (most expensive by total spend)
    let pipeline_rows = sqlx::query(
        "SELECT pipeline_name, (SELECT path FROM projects WHERE id = project_id) AS project_path,
                SUM(cost) AS total_cost_usd, COUNT(*) AS run_count, AVG(duration) AS avg_dur
         FROM (SELECT pipeline_name, project_id, (julianday(finished_at) - julianday(started_at)) * 86400 AS duration,
                      (SELECT COALESCE(SUM(cost_usd), 0.0) FROM run_steps WHERE run_id = runs.id) AS cost
               FROM runs WHERE (?1 IS NULL OR project_id = ?1) AND (?2 IS NULL OR started_at >= ?2))
         GROUP BY project_id, pipeline_name
         HAVING total_cost_usd > 0
         ORDER BY total_cost_usd DESC LIMIT 10",
    )
    .bind(project)
    .bind(since)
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
                project_path: r.get("project_path"),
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

    let model_rows = sqlx::query(
        "SELECT model, COALESCE(SUM(cost_usd), 0.0) AS cost, COUNT(*) - COUNT(cost_usd) AS unknown,
                SUM(input_tokens) AS input, SUM(output_tokens) AS output
         FROM model_costs WHERE run_id IN
            (SELECT id FROM runs WHERE (?1 IS NULL OR project_id = ?1) AND (?2 IS NULL OR started_at >= ?2))
         GROUP BY model ORDER BY cost DESC, model",
    )
    .bind(project)
    .bind(since)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("get_usage_stats models failed: {}", e))?;
    let model_cost = |r: &sqlx::sqlite::SqliteRow| ModelCost {
        model: r.get("model"),
        cost_usd: r.get("cost"),
        unknown: r.get("unknown"),
        tokens: Tokens { input: r.get("input"), output: r.get("output") },
    };
    let models = model_rows.iter().map(model_cost).collect();

    let mut projects = Vec::new();
    if project.is_none() {
        let rows = sqlx::query(
            "SELECT (SELECT path FROM projects WHERE id = project_id) AS project_path, COUNT(*) AS runs,
                    SUM((SELECT COALESCE(SUM(cost_usd), 0.0) FROM run_steps WHERE run_id = runs.id)) AS cost
             FROM runs WHERE ?1 IS NULL OR started_at >= ?1 GROUP BY project_id ORDER BY cost DESC, project_path",
        )
        .bind(since)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("get_usage_stats projects failed: {}", e))?;
        projects.extend(rows.iter().map(|r| ProjectCost { project_path: r.get("project_path"), cost_usd: r.get("cost"), runs: r.get("runs") }));
    }

    Ok(UsageStats {
        total_cost_usd,
        total_runs,
        total_ai_steps,
        avg_cost_per_run,
        avg_cost_per_ai_step,
        avg_duration_secs,
        runs,
        top_nodes,
        top_pipelines,
        models,
        projects,
    })
}

fn read_results(json: Option<String>) -> BTreeMap<String, String> {
    json.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default()
}

/// What the latest successful step that was given exactly the same thing to do gave: its
/// output, and its results that have a name.
pub async fn find_cached_step(pool: &SqlitePool, hash: &str) -> Result<Option<(String, BTreeMap<String, String>)>, String> {
    sqlx::query(
        "SELECT log_output, results_json FROM run_steps
         WHERE instructions_hash = ? AND status = 'Success' AND log_output IS NOT NULL
         ORDER BY id DESC LIMIT 1",
    )
    .bind(hash)
    .fetch_optional(pool)
    .await
    .map(|row| row.map(|r| (r.get("log_output"), read_results(r.get("results_json")))))
    .map_err(|e| format!("find_cached_step failed: {}", e))
}

/// What an AI step costs on average in this project or, if it never ran any, in all of them.
pub async fn get_avg_ai_step_cost(pool: &SqlitePool, project_path: &str) -> Result<Option<f64>, String> {
    let row = sqlx::query(
        "SELECT AVG(s.cost_usd) FILTER (WHERE r.project_id = ?) as here, AVG(s.cost_usd) as anywhere
         FROM run_steps s JOIN runs r ON r.id = s.run_id WHERE s.cost_usd > 0",
    )
    .bind(project_id(pool, project_path).await?)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("get_avg_ai_step_cost failed: {}", e))?;
    Ok(row.get::<Option<f64>, _>("here").or(row.get("anywhere")))
}
