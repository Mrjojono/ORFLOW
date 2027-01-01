//! The work to do in a project: its tasks, what users said of it, and what happened. In the
//! database of the app, not in the folder of the project: what users say may be private.
//!
//! A run asked for a task (`How.task`) moves it: in progress when it starts, to check when it
//! succeeds. Only the user says that a task is done.

use crate::db;
use crate::how::{Extent, How};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection, SqlitePool};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Todo,
    Doing,
    /// A run ended well: the user has to look at what it did.
    Review,
    Done,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::Todo => "todo",
            State::Doing => "doing",
            State::Review => "review",
            State::Done => "done",
        }
    }

    fn read(name: &str) -> Self {
        [State::Doing, State::Review, State::Done].into_iter().find(|s| s.name() == name).unwrap_or(State::Todo)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub details: String,
    pub state: State,
    pub created_at: String,
    /// When it came in this state.
    pub moved_at: String,
    /// How many runs were asked for it, what they cost, and the last one.
    pub runs: i64,
    pub cost_usd: f64,
    pub last_run: Option<LastRun>,
    /// How many users asked for it.
    pub feedback: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastRun {
    pub id: String,
    pub pipeline_name: String,
    pub status: String,
}

/// Something a user said.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Feedback {
    pub id: i64,
    pub text: String,
    /// Who said it, or where. May be empty.
    pub source: String,
    pub created_at: String,
    /// The task made of it.
    pub task: Option<TaskRef>,
    /// Nothing will be done about it.
    pub aside: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskRef {
    pub id: i64,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Activity {
    pub at: String,
    /// `added`, `moved`, `removed`, `feedback`, `planned` (a task was made of it) or `run`.
    pub what: String,
    /// Title of the task, start of what the user said, or name of the pipeline.
    pub title: String,
    /// New state of the task, or how the run ended.
    pub detail: Option<String>,
    /// None: no task, or it no longer exists.
    pub task_id: Option<i64>,
    /// For a run: title of its task.
    pub task_title: Option<String>,
    pub run_id: Option<String>,
}

type Done<T> = Result<T, String>;

fn failed(what: &'static str) -> impl Fn(sqlx::Error) -> String {
    move |e| format!("{} failed: {}", what, e)
}

const GONE: &str = "This task no longer exists";

/// Longest title made from a text.
const TITLE: usize = 80;

fn clean_title(title: &str) -> Done<String> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() { Err("A task needs a title".into()) } else { Ok(title) }
}

/// The first line of a text, cut between two words if it is long.
fn title_of(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    if line.chars().count() <= TITLE {
        return line.to_string();
    }
    let start: String = line.chars().take(TITLE - 1).collect();
    let cut = start.rsplit_once(char::is_whitespace).map_or(start.as_str(), |(before, _)| before);
    format!("{}…", cut.trim_end())
}

/// Number of the project, which starts to exist here if nothing ever ran in it.
async fn project(db: &mut SqliteConnection, path: &str) -> Result<i64, sqlx::Error> {
    let now = now();
    sqlx::query("INSERT OR IGNORE INTO projects (path, created_at) VALUES (?, ?)").bind(path).bind(now).execute(&mut *db).await?;
    sqlx::query_scalar("SELECT id FROM projects WHERE path = ?").bind(path).fetch_one(db).await
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// What to remember of a change. Runs are not written here: the history has them.
#[derive(Default)]
struct Note<'a> {
    what: &'a str,
    title: &'a str,
    detail: Option<&'a str>,
    task: Option<i64>,
}

async fn note(db: &mut SqliteConnection, project: i64, note: Note<'_>) -> Result<(), sqlx::Error> {
    let query = sqlx::query("INSERT INTO activity (project_id, at, what, title, detail, task_id) VALUES (?, ?, ?, ?, ?, ?)");
    query.bind(project).bind(now()).bind(note.what).bind(note.title).bind(note.detail).bind(note.task).execute(db).await.map(drop)
}

// --- Tasks ---

/// Each state in the order chosen by the user. Those that are done: the latest first.
pub async fn list(pool: &SqlitePool, path: &str) -> Done<Vec<Task>> {
    let rows = sqlx::query(
        "SELECT *,
            (SELECT COUNT(*) FROM runs WHERE task_id = tasks.id) AS runs,
            (SELECT COALESCE(SUM(cost_usd), 0.0) FROM run_steps WHERE run_id IN (SELECT id FROM runs WHERE task_id = tasks.id)) AS cost_usd,
            (SELECT json_object('id', id, 'pipeline_name', pipeline_name, 'status', status) FROM runs
                WHERE task_id = tasks.id ORDER BY started_at DESC LIMIT 1) AS last_run,
            (SELECT COUNT(*) FROM feedback WHERE task_id = tasks.id) AS feedback
         FROM tasks WHERE project_id = (SELECT id FROM projects WHERE path = ?)
         ORDER BY CASE state WHEN 'done' THEN 0 ELSE rank END, moved_at DESC, id DESC",
    );
    let rows = rows.bind(path).fetch_all(pool).await.map_err(failed("list_tasks"))?;
    Ok(rows.iter().map(read_task).collect())
}

fn read_task(r: &SqliteRow) -> Task {
    Task {
        id: r.get("id"),
        title: r.get("title"),
        details: r.get("details"),
        state: State::read(r.get("state")),
        created_at: r.get("created_at"),
        moved_at: r.get("moved_at"),
        runs: r.get("runs"),
        cost_usd: r.get("cost_usd"),
        last_run: r.get::<Option<String>, _>("last_run").and_then(|json| serde_json::from_str(&json).ok()),
        feedback: r.get("feedback"),
    }
}

async fn insert(db: &mut SqliteConnection, project: i64, title: &str, details: &str) -> Result<i64, sqlx::Error> {
    let query = sqlx::query_scalar(
        "INSERT INTO tasks (project_id, title, details, state, rank, created_at, moved_at)
         VALUES (?1, ?2, ?3, 'todo', (SELECT COALESCE(MAX(rank), 0) + 1 FROM tasks WHERE project_id = ?1), ?4, ?4) RETURNING id",
    );
    query.bind(project).bind(title).bind(details).bind(now()).fetch_one(db).await
}

pub async fn add(pool: &SqlitePool, path: &str, title: &str, details: &str) -> Done<i64> {
    let (title, failed) = (clean_title(title)?, failed("add_task"));
    let mut all = pool.begin_with(WRITES).await.map_err(&failed)?;
    let project = project(&mut all, path).await.map_err(&failed)?;
    let id = insert(&mut all, project, &title, details.trim()).await.map_err(&failed)?;
    note(&mut all, project, Note { what: "added", title: &title, task: Some(id), ..Default::default() }).await.map_err(&failed)?;
    all.commit().await.map_err(&failed)?;
    Ok(id)
}

/// A transaction that reads, then writes, fails at once if another one wrote meanwhile. Saying
/// from the start that it writes makes it wait for its turn.
const WRITES: &str = "BEGIN IMMEDIATE";

/// None: as it was.
pub async fn edit(pool: &SqlitePool, path: &str, id: i64, title: Option<&str>, details: Option<&str>) -> Done<()> {
    let title = title.map(clean_title).transpose()?;
    let query = sqlx::query(
        "UPDATE tasks SET title = COALESCE(?, title), details = COALESCE(?, details)
         WHERE id = ? AND project_id = (SELECT id FROM projects WHERE path = ?)",
    );
    let done = query.bind(title).bind(details).bind(id).bind(path).execute(pool).await.map_err(failed("edit_task"))?;
    if done.rows_affected() == 0 { Err(GONE.into()) } else { Ok(()) }
}

/// Put a task in a state, before another one of this state, or after them all.
pub async fn place(pool: &SqlitePool, path: &str, id: i64, state: State, before: Option<i64>) -> Done<()> {
    let failed = failed("move_task");
    let mut all = pool.begin_with(WRITES).await.map_err(&failed)?;
    let found = sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = ? AND project_id = (SELECT id FROM projects WHERE path = ?)");
    let project: Option<i64> = found.bind(id).bind(path).fetch_optional(&mut *all).await.map_err(&failed)?;
    put(&mut all, project.ok_or(GONE)?, id, state, before).await.map_err(&failed)?;
    all.commit().await.map_err(&failed)
}

async fn put(db: &mut SqliteConnection, project: i64, id: i64, state: State, before: Option<i64>) -> Result<(), sqlx::Error> {
    let row = sqlx::query("SELECT title, state FROM tasks WHERE id = ?").bind(id).fetch_one(&mut *db).await?;
    if State::read(row.get("state")) != state {
        let moved = sqlx::query("UPDATE tasks SET state = ?, moved_at = ? WHERE id = ?");
        moved.bind(state.name()).bind(now()).bind(id).execute(&mut *db).await?;
        note(db, project, Note { what: "moved", title: row.get("title"), detail: Some(state.name()), task: Some(id) }).await?;
    }
    let others = sqlx::query_scalar("SELECT id FROM tasks WHERE project_id = ? AND state = ? AND id <> ? ORDER BY rank, id");
    let mut order: Vec<i64> = others.bind(project).bind(state.name()).bind(id).fetch_all(&mut *db).await?;
    let at = before.and_then(|b| order.iter().position(|o| *o == b)).unwrap_or(order.len());
    order.insert(at, id);
    // All at once: a column can hold hundreds of them
    let ranks = sqlx::query("UPDATE tasks SET rank = o.key + 1 FROM json_each(?) AS o WHERE tasks.id = o.value");
    ranks.bind(serde_json::json!(order).to_string()).execute(db).await.map(drop)
}

/// Its runs stay in the history, and what users said waits for an answer again.
pub async fn remove(pool: &SqlitePool, path: &str, id: i64) -> Done<()> {
    let failed = failed("remove_task");
    let mut all = pool.begin_with(WRITES).await.map_err(&failed)?;
    let gone = sqlx::query("DELETE FROM tasks WHERE id = ? AND project_id = (SELECT id FROM projects WHERE path = ?) RETURNING title, project_id");
    let gone = gone.bind(id).bind(path).fetch_optional(&mut *all).await.map_err(&failed)?.ok_or(GONE)?;
    let removed = Note { what: "removed", title: gone.get("title"), ..Default::default() };
    note(&mut all, gone.get("project_id"), removed).await.map_err(&failed)?;
    all.commit().await.map_err(&failed)
}

// --- Their runs ---

pub async fn exists(pool: &SqlitePool, path: &str, id: i64) -> Done<bool> {
    let query = sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE id = ? AND project_id = (SELECT id FROM projects WHERE path = ?)");
    query.bind(id).bind(path).fetch_one(pool).await.map(|n: i64| n > 0).map_err(failed("find_task"))
}

/// The latest first.
pub async fn runs(pool: &SqlitePool, path: &str, id: i64) -> Done<Vec<db::RunRow>> {
    if exists(pool, path, id).await? { db::list_task_runs(pool, id).await } else { Err(GONE.into()) }
}

async fn follow(pool: &SqlitePool, id: i64, state: State) -> Result<(), sqlx::Error> {
    let mut all = pool.begin_with(WRITES).await?;
    let task = sqlx::query("SELECT project_id, state FROM tasks WHERE id = ?").bind(id).fetch_optional(&mut *all).await?;
    if let Some(task) = task.filter(|t| State::read(t.get("state")) != state) {
        put(&mut all, task.get("project_id"), id, state, None).await?;
    }
    all.commit().await
}

/// Test data, or a part without what follows: it says nothing of the task.
fn is_trial(how: &How) -> bool {
    how.samples || how.part.as_ref().is_some_and(|p| p.extent != Extent::From)
}

/// A run was asked for it: work goes on, even if it was thought to be over.
pub async fn run_asked(pool: &SqlitePool, how: &How) {
    let Some(id) = how.task.filter(|_| !is_trial(how)) else { return };
    if let Err(e) = follow(pool, id, State::Doing).await {
        log::error!("Task {} did not follow its run: {}", id, e);
    }
}

/// Its run is over, and recorded as such. The task is only moved if the whole work was done,
/// for real, and the user has not put it elsewhere meanwhile.
pub async fn run_ended(pool: &SqlitePool, how: &How, status: &str) {
    let Some(id) = how.task.filter(|_| status == "success" && !is_trial(how)) else { return };
    let moved = async {
        let state: Option<String> = sqlx::query_scalar("SELECT state FROM tasks WHERE id = ?").bind(id).fetch_optional(pool).await?;
        let others = sqlx::query_scalar("SELECT how_json FROM runs WHERE task_id = ? AND status IN ('queued', 'running')");
        let others: Vec<Option<String>> = others.bind(id).fetch_all(pool).await?;
        let works = |how: &Option<String>| !how.as_deref().and_then(|h| serde_json::from_str(h).ok()).is_some_and(|how| is_trial(&how));
        if state.as_deref() == Some(State::Doing.name()) && !others.iter().any(works) {
            follow(pool, id, State::Review).await?;
        }
        Ok::<_, sqlx::Error>(())
    };
    if let Err(e) = moved.await {
        log::error!("Task {} did not follow its run: {}", id, e);
    }
}

// --- What users say ---

/// The latest first.
pub async fn list_feedback(pool: &SqlitePool, path: &str) -> Done<Vec<Feedback>> {
    let rows = sqlx::query(
        "SELECT f.*, t.title AS task_title FROM feedback f LEFT JOIN tasks t ON t.id = f.task_id
         WHERE f.project_id = (SELECT id FROM projects WHERE path = ?) ORDER BY f.created_at DESC, f.id DESC",
    );
    let rows = rows.bind(path).fetch_all(pool).await.map_err(failed("list_feedback"))?;
    Ok(rows.iter().map(|r| Feedback {
        id: r.get("id"),
        text: r.get("text"),
        source: r.get("source"),
        created_at: r.get("created_at"),
        task: r.get::<Option<i64>, _>("task_id").map(|id| TaskRef { id, title: r.get("task_title") }),
        aside: r.get("aside"),
    }).collect())
}

pub async fn add_feedback(pool: &SqlitePool, path: &str, text: &str, source: &str) -> Done<i64> {
    let (text, failed) = (text.trim(), failed("add_feedback"));
    if text.is_empty() {
        return Err("Write what the user said".into());
    }
    let mut all = pool.begin_with(WRITES).await.map_err(&failed)?;
    let project = project(&mut all, path).await.map_err(&failed)?;
    let query = sqlx::query_scalar("INSERT INTO feedback (project_id, text, source, created_at) VALUES (?, ?, ?, ?) RETURNING id");
    let id = query.bind(project).bind(text).bind(source.trim()).bind(now()).fetch_one(&mut *all).await.map_err(&failed)?;
    note(&mut all, project, Note { what: "feedback", title: &title_of(text), ..Default::default() }).await.map_err(&failed)?;
    all.commit().await.map_err(&failed)?;
    Ok(id)
}

/// Say what becomes of it: a task that exists, nothing, or not decided yet.
pub async fn sort_feedback(pool: &SqlitePool, path: &str, id: i64, task: Option<i64>, aside: bool) -> Done<()> {
    if let Some(task) = task {
        if !exists(pool, path, task).await? {
            return Err(GONE.into());
        }
    }
    let query = sqlx::query("UPDATE feedback SET task_id = ?, aside = ? WHERE id = ? AND project_id = (SELECT id FROM projects WHERE path = ?)");
    let done = query.bind(task).bind(aside && task.is_none()).bind(id).bind(path).execute(pool).await.map_err(failed("sort_feedback"))?;
    if done.rows_affected() == 0 { Err("It no longer exists".into()) } else { Ok(()) }
}

/// Make a task of it. Returns the task, the one it already has if there is one.
pub async fn plan(pool: &SqlitePool, path: &str, id: i64) -> Done<i64> {
    let failed = failed("plan_feedback");
    let mut all = pool.begin_with(WRITES).await.map_err(&failed)?;
    let query = sqlx::query("SELECT * FROM feedback WHERE id = ? AND project_id = (SELECT id FROM projects WHERE path = ?)");
    let said = query.bind(id).bind(path).fetch_optional(&mut *all).await.map_err(&failed)?.ok_or("It no longer exists")?;
    if let Some(task) = said.get("task_id") {
        return Ok(task);
    }
    let (project, text, source): (i64, String, String) = (said.get("project_id"), said.get("text"), said.get("source"));
    let title = title_of(&text);
    let mut details = if title == text { String::new() } else { text };
    if !source.is_empty() {
        details = format!("{}\n\nFrom: {}", details, source);
    }
    let task = insert(&mut all, project, &clean_title(&title)?, details.trim()).await.map_err(&failed)?;
    let linked = sqlx::query("UPDATE feedback SET task_id = ?, aside = 0 WHERE id = ?").bind(task).bind(id).execute(&mut *all).await;
    linked.map_err(&failed)?;
    note(&mut all, project, Note { what: "planned", title: &title, task: Some(task), ..Default::default() }).await.map_err(&failed)?;
    all.commit().await.map_err(&failed)?;
    Ok(task)
}

pub async fn remove_feedback(pool: &SqlitePool, path: &str, id: i64) -> Done<()> {
    let query = sqlx::query("DELETE FROM feedback WHERE id = ? AND project_id = (SELECT id FROM projects WHERE path = ?)");
    query.bind(id).bind(path).execute(pool).await.map(drop).map_err(failed("remove_feedback"))
}

// --- What happened ---

/// Tasks, what users said and runs, the latest first.
pub async fn activity(pool: &SqlitePool, path: &str, limit: u32) -> Done<Vec<Activity>> {
    let rows = sqlx::query(
        "WITH here AS (SELECT id FROM projects WHERE path = ?1)
         SELECT * FROM (
            SELECT at, what, title, detail, task_id, NULL AS task_title, NULL AS run_id, id AS n
                FROM activity WHERE project_id = (SELECT id FROM here) ORDER BY at DESC, id DESC LIMIT ?2)
         UNION ALL SELECT * FROM (
            SELECT COALESCE(finished_at, started_at) AS at, 'run', pipeline_name, status, task_id,
                (SELECT title FROM tasks WHERE id = runs.task_id), id, 0
                FROM runs WHERE project_id = (SELECT id FROM here) ORDER BY at DESC LIMIT ?2)
         ORDER BY at DESC, n DESC LIMIT ?2",
    );
    let rows = rows.bind(path).bind(limit).fetch_all(pool).await.map_err(failed("list_activity"))?;
    Ok(rows.iter().map(|r| Activity {
        at: r.get("at"),
        what: r.get("what"),
        title: r.get("title"),
        detail: r.get("detail"),
        task_id: r.get("task_id"),
        task_title: r.get("task_title"),
        run_id: r.get("run_id"),
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::how::Part;

    /// One connection only: each one would have its own database in memory.
    async fn pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        crate::migrations::run(&pool, std::path::Path::new("")).await.unwrap();
        pool
    }
    async fn column(pool: &SqlitePool, state: State) -> Vec<String> {
        list(pool, "/a").await.unwrap().into_iter().filter(|t| t.state == state).map(|t| t.title).collect()
    }
    async fn told(pool: &SqlitePool) -> Vec<String> {
        let all = activity(pool, "/a", 50).await.unwrap().into_iter().rev();
        all.map(|a| format!("{} {}{}", a.what, a.title, a.detail.map(|d| format!(": {d}")).unwrap_or_default())).collect()
    }
    fn of(task: i64) -> How {
        How { task: Some(task), ..Default::default() }
    }
    async fn asked(pool: &SqlitePool, id: &str, how: &How) {
        db::insert_run(pool, &db::NewRun { id, pipeline_name: "P", project_path: "/a", how: how.clone(), ..Default::default() }).await.unwrap();
        run_asked(pool, how).await;
    }
    async fn ended(pool: &SqlitePool, id: &str, how: &How, status: &str) {
        db::update_run_status(pool, id, status, None).await.unwrap();
        run_ended(pool, how, status).await;
    }

    #[tokio::test]
    async fn tasks_keep_the_order_the_user_gives_them() {
        let db = pool().await;
        let mut ids = vec![];
        for title in ["un", "deux", "  trois\n fois "] {
            ids.push(add(&db, "/a", title, "").await.unwrap());
        }
        assert_eq!(column(&db, State::Todo).await, ["un", "deux", "trois fois"]);
        place(&db, "/a", ids[2], State::Todo, Some(ids[0])).await.unwrap();
        assert_eq!(column(&db, State::Todo).await, ["trois fois", "un", "deux"]);
        place(&db, "/a", ids[0], State::Doing, None).await.unwrap();
        place(&db, "/a", ids[1], State::Doing, Some(ids[0])).await.unwrap();
        assert_eq!((column(&db, State::Todo).await, column(&db, State::Doing).await), (vec!["trois fois".into()], vec!["deux".into(), "un".into()]));
        // What is done is shown by date
        for id in [ids[1], ids[0]] {
            place(&db, "/a", id, State::Done, None).await.unwrap();
        }
        assert_eq!(column(&db, State::Done).await, ["un", "deux"]);
        assert!(add(&db, "/a", " \n", "").await.is_err());
        // A change of order alone is not worth telling
        assert_eq!(told(&db).await.iter().filter(|l| l.starts_with("moved")).count(), 4);
    }

    #[tokio::test]
    async fn a_project_cannot_reach_the_tasks_of_another() {
        let db = pool().await;
        let id = add(&db, "/a", "à moi", "détail").await.unwrap();
        let said = add_feedback(&db, "/a", "lent", "").await.unwrap();
        assert!(list(&db, "/b").await.unwrap().is_empty() && activity(&db, "/b", 9).await.unwrap().is_empty());
        assert!(edit(&db, "/b", id, Some("pris"), None).await.is_err());
        assert!(place(&db, "/b", id, State::Done, None).await.is_err());
        assert!(remove(&db, "/b", id).await.is_err() && runs(&db, "/b", id).await.is_err());
        assert!(plan(&db, "/b", said).await.is_err() && sort_feedback(&db, "/b", said, None, true).await.is_err());
        let other = add(&db, "/b", "autre", "").await.unwrap();
        assert!(sort_feedback(&db, "/a", said, Some(other), false).await.is_err());
        edit(&db, "/a", id, None, Some("nouveau")).await.unwrap();
        let task = &list(&db, "/a").await.unwrap()[0];
        assert_eq!((task.title.as_str(), task.details.as_str()), ("à moi", "nouveau"));
    }

    #[tokio::test]
    async fn a_task_follows_its_runs_up_to_the_check() {
        let db = pool().await;
        let id = add(&db, "/a", "panier", "").await.unwrap();
        let state = || async { list(&db, "/a").await.unwrap()[0].state };
        asked(&db, "r1", &of(id)).await;
        assert_eq!(state().await, State::Doing);
        ended(&db, "r1", &of(id), "failed").await;
        assert_eq!(state().await, State::Doing);
        // Two at once: the last one to end decides
        asked(&db, "r2", &of(id)).await;
        asked(&db, "r3", &of(id)).await;
        ended(&db, "r2", &of(id), "success").await;
        assert_eq!(state().await, State::Doing);
        ended(&db, "r3", &of(id), "success").await;
        assert_eq!(state().await, State::Review);
        // Never done by itself, and back in progress if it is asked again
        place(&db, "/a", id, State::Done, None).await.unwrap();
        asked(&db, "r4", &of(id)).await;
        assert_eq!(state().await, State::Doing);
        // The user has put it elsewhere meanwhile
        place(&db, "/a", id, State::Todo, None).await.unwrap();
        ended(&db, "r4", &of(id), "success").await;
        assert_eq!(state().await, State::Todo);

        let task = list(&db, "/a").await.unwrap().remove(0);
        assert_eq!((task.runs, task.last_run.unwrap().id.as_str()), (4, "r4"));
        let all = runs(&db, "/a", id).await.unwrap();
        assert_eq!((all.len(), all[0].id.as_str(), all[0].task.as_ref().unwrap().title.as_str()), (4, "r4", "panier"));
        assert!(told(&db).await.contains(&"run P: failed".to_string()));
    }

    #[tokio::test]
    async fn a_trial_changes_nothing() {
        let db = pool().await;
        let id = add(&db, "/a", "panier", "").await.unwrap();
        let part = |extent| How { part: Some(Part { extent, step: "x".into() }), ..of(id) };
        let trials = [part(Extent::Only), part(Extent::Until), How { samples: true, ..of(id) }];
        for state in [State::Todo, State::Doing, State::Done] {
            place(&db, "/a", id, state, None).await.unwrap();
            for (i, how) in trials.iter().enumerate() {
                let run = format!("{}{i}", state.name());
                asked(&db, &run, how).await;
                assert_eq!(list(&db, "/a").await.unwrap()[0].state, state);
                ended(&db, &run, how, "success").await;
                assert_eq!(list(&db, "/a").await.unwrap()[0].state, state);
            }
        }
        // Nor does it hold back a real run that is over before it
        asked(&db, "real", &part(Extent::From)).await;
        asked(&db, "trial", &trials[2]).await;
        ended(&db, "real", &part(Extent::From), "success").await;
        assert_eq!(list(&db, "/a").await.unwrap()[0].state, State::Review);
    }

    #[tokio::test]
    async fn tasks_can_move_while_a_run_writes() {
        let dir = std::env::temp_dir().join(format!("agentflow-tasks-{}", uuid::Uuid::new_v4()));
        let db = db::open(&dir).await.unwrap();
        let id = add(&db, "/a", "panier", "").await.unwrap();
        let other = add(&db, "/a", "facture", "").await.unwrap();
        let move_one = |id: i64| {
            let db = db.clone();
            tokio::spawn(async move {
                for i in 0..60 {
                    place(&db, "/a", id, [State::Doing, State::Todo][i % 2], None).await?;
                }
                Done::Ok(())
            })
        };
        let moves = [move_one(id), move_one(other)];
        for moved in moves {
            assert_eq!(moved.await.unwrap(), Ok(()));
        }
        db.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_long_run_that_just_ended_is_shown() {
        let db = pool().await;
        for (id, from, to) in [("long", "01", "09"), ("a", "02", "03"), ("b", "04", "05")] {
            db::insert_run(&db, &db::NewRun { id, pipeline_name: id, project_path: "/a", ..Default::default() }).await.unwrap();
            let dates = sqlx::query("UPDATE runs SET started_at = ?, finished_at = ? WHERE id = ?");
            dates.bind(format!("2026-01-{from}")).bind(format!("2026-01-{to}")).bind(id).execute(&db).await.unwrap();
        }
        let shown: Vec<_> = activity(&db, "/a", 2).await.unwrap().into_iter().map(|a| a.title).collect();
        assert_eq!(shown, ["long", "b"]);
    }

    #[tokio::test]
    async fn what_users_say_becomes_a_task_and_waits_again_without_it() {
        let db = pool().await;
        let long = "Le panier se vide tout seul quand je reviens en arrière depuis la page de paiement, c'est pénible\nsur mon téléphone";
        let said = add_feedback(&db, "/a", long, "Léa, par mail").await.unwrap();
        let task = plan(&db, "/a", said).await.unwrap();
        assert_eq!(plan(&db, "/a", said).await.unwrap(), task, "twice gives the same one");
        let made = list(&db, "/a").await.unwrap().remove(0);
        assert_eq!(made.title, "Le panier se vide tout seul quand je reviens en arrière depuis la page de…");
        assert_eq!((made.details, made.feedback), (format!("{long}\n\nFrom: Léa, par mail"), 1));

        let other = add_feedback(&db, "/a", "Pareil", "").await.unwrap();
        sort_feedback(&db, "/a", other, Some(task), true).await.unwrap();
        let all = list_feedback(&db, "/a").await.unwrap();
        assert_eq!(all.iter().map(|f| (f.task.as_ref().map(|t| t.id), f.aside)).collect::<Vec<_>>(), [(Some(task), false); 2]);

        asked(&db, "r1", &of(task)).await;
        remove(&db, "/a", task).await.unwrap();
        assert!(list_feedback(&db, "/a").await.unwrap().iter().all(|f| f.task.is_none() && !f.aside));
        assert!(db::get_run(&db, "r1").await.unwrap().unwrap().task.is_none(), "the run stays");
        // A new task never takes the number of one that is gone: old runs would be given to it
        assert!(add(&db, "/a", "suivante", "").await.unwrap() > task);
        assert!(told(&db).await.iter().any(|l| l.starts_with("removed Le panier")));
    }

    #[test]
    fn titles_are_the_first_line() {
        assert_eq!(title_of("\n  Court  \nsuite"), "Court");
        assert_eq!(title_of(&"é".repeat(200)).chars().count(), TITLE);
    }
}
