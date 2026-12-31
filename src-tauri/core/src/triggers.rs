//! Starts pipelines at set times or when files change, as long as the app is open.
//!
//! A pipeline says when it wants to start. That it may do so is the user's decision, kept with
//! the app and not in the project: one that was downloaded never starts by itself.

use crate::db::{self, TriggerRow};
use crate::engine::{Engine, Events, Request};
use crate::how::{Cause, How};
use crate::pipelines::{self, Pipeline};
use crate::schedule::Start;
use crate::watch::Watch;
use crate::{nodes, projects};
use chrono::{DateTime, Local, TimeDelta, Utc};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::Mutex;

/// A time is missed when it is noticed later than that.
const LATE: TimeDelta = TimeDelta::seconds(60);
/// Between two attempts to read what could not be.
const AGAIN: Duration = Duration::from_secs(10);
/// Files told to the pipeline.
const MAX_FILES: usize = 1_000;

/// A pipeline that may start by itself, as shown to the user.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TriggerView {
    pub project_path: String,
    pub pipeline_id: String,
    pub pipeline_name: Option<String>,
    /// None: it waits for files, or for its problem to be solved.
    pub next_at: Option<DateTime<Utc>>,
    pub last_run_at: Option<DateTime<Utc>>,
    /// Why it will not start.
    pub problem: Option<String>,
    /// Why it did not start the last time.
    pub missed: Option<Missed>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Missed {
    pub at: DateTime<Utc>,
    pub why: String,
}

struct Armed {
    row: TriggerRow,
    /// Its file when it was last read, and when that was.
    file: Option<(PathBuf, Option<SystemTime>)>,
    read_at: Option<Instant>,
    pipeline: Option<Pipeline>,
    start: Option<Start>,
    watch: Option<Watch>,
    /// Runs asked for in the project, the last time files were looked at.
    asked: u64,
    /// A run may have changed files since.
    stale: bool,
    problem: Option<String>,
    missed: Option<Missed>,
}

impl Armed {
    fn new(row: TriggerRow) -> Self {
        Self {
            row, file: None, read_at: None, pipeline: None, start: None, watch: None,
            asked: 0, stale: false, problem: None, missed: None,
        }
    }

    fn is(&self, project_path: &str, pipeline_id: &str) -> bool {
        self.row.project_path == project_path && self.row.pipeline_id == pipeline_id
    }

    fn next(&self) -> Option<DateTime<Utc>> {
        match &self.start {
            Some(Start::Times { times, .. }) => times.next(&self.row.checked_at, &Local),
            _ => None,
        }
    }

    fn view(&self) -> TriggerView {
        TriggerView {
            project_path: self.row.project_path.clone(),
            pipeline_id: self.row.pipeline_id.clone(),
            pipeline_name: self.pipeline.as_ref().map(|p| p.name.clone()),
            next_at: self.next().filter(|_| self.problem.is_none()),
            last_run_at: self.row.last_run_at,
            problem: self.problem.clone(),
            missed: self.missed.clone(),
        }
    }
}

#[derive(Clone)]
pub struct Triggers {
    engine: Engine,
    events: Arc<dyn Events>,
    /// Where the rights of the projects are kept.
    data_dir: PathBuf,
    armed: Arc<Mutex<Vec<Armed>>>,
    /// As last shown.
    views: Arc<std::sync::Mutex<Vec<TriggerView>>>,
    cli_path: Arc<std::sync::Mutex<String>>,
}

impl Triggers {
    pub fn new(engine: Engine, events: Arc<dyn Events>, data_dir: PathBuf) -> Self {
        Self { engine, events, data_dir, armed: Default::default(), views: Default::default(), cli_path: Default::default() }
    }

    /// Find those that were on when the app was last closed.
    pub async fn load(&self) -> Result<(), String> {
        let rows = db::list_triggers(&self.engine.pool).await?;
        *self.armed.lock().await = rows.into_iter().map(Armed::new).collect();
        Ok(())
    }

    /// Never ends.
    pub async fn watch_over(self) {
        loop {
            self.tick(Utc::now()).await;
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    pub fn set_cli_path(&self, path: Option<&str>) {
        *self.cli_path.lock().unwrap_or_else(|e| e.into_inner()) = path.unwrap_or_default().to_string();
    }

    pub fn list(&self) -> Vec<TriggerView> {
        self.views.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Let this pipeline start by itself, or no longer.
    pub async fn set(&self, project_path: &str, pipeline_id: &str, on: bool) -> Result<(), String> {
        if on {
            projects::check_trusted(project_path)?;
            let (_, pipeline) = pipelines::load_by_id(project_path, pipeline_id)?;
            nodes::check(&pipeline, project_path)?;
            nodes::start_of(&pipeline)?.ok_or("Nothing in this pipeline says when it starts")?;
        }
        let mut armed = self.armed.lock().await;
        if on {
            if !armed.iter().any(|a| a.is(project_path, pipeline_id)) {
                let row = TriggerRow { project_path: project_path.into(), pipeline_id: pipeline_id.into(), checked_at: Utc::now(), last_run_at: None };
                db::save_trigger(&self.engine.pool, &row).await?;
                armed.push(Armed::new(row));
            }
            for one in armed.iter_mut().filter(|a| a.is(project_path, pipeline_id)) {
                self.refresh(one, Utc::now()).await;
            }
        } else {
            db::delete_trigger(&self.engine.pool, project_path, pipeline_id).await?;
            armed.retain(|a| !a.is(project_path, pipeline_id));
        }
        self.show(&armed);
        Ok(())
    }

    fn show(&self, armed: &[Armed]) {
        let now: Vec<_> = armed.iter().map(Armed::view).collect();
        let mut views = self.views.lock().unwrap_or_else(|e| e.into_inner());
        if *views != now {
            self.events.send("triggers-changed", serde_json::json!(now));
            *views = now;
        }
    }

    /// Look at each of them once.
    pub async fn tick(&self, now: DateTime<Utc>) {
        let mut armed = self.armed.lock().await;
        for one in armed.iter_mut() {
            self.refresh(one, now).await;
            if one.problem.is_some() {
                continue;
            }
            match one.start.clone() {
                Some(Start::Times { late, .. }) => self.check_time(one, late, now).await,
                Some(Start::Files(patterns)) => self.check_files(one, &patterns, now).await,
                None => {}
            }
        }
        self.show(&armed);
    }

    /// Read its file again if it changed.
    async fn refresh(&self, one: &mut Armed, now: DateTime<Utc>) {
        let modified = |path: &Path| std::fs::metadata(path).ok()?.modified().ok();
        let same = match &one.file {
            Some((path, stamp)) => stamp.is_some() && modified(path) == *stamp,
            None => one.read_at.is_some_and(|at| at.elapsed() < AGAIN),
        };
        if same {
            return;
        }
        one.read_at = Some(Instant::now());
        match self.read(&one.row) {
            Ok((path, pipeline, start)) => {
                if one.start.as_ref().is_some_and(|before| *before != start) {
                    // Times before the change were those of another choice
                    one.row.checked_at = now;
                    one.watch = None;
                    self.save(one).await;
                }
                one.file = Some((path.clone(), modified(&path)));
                (one.pipeline, one.start, one.problem) = (Some(pipeline), Some(start), None);
            }
            Err(e) => (one.file, one.problem) = (None, Some(e)),
        }
    }

    fn read(&self, row: &TriggerRow) -> Result<(PathBuf, Pipeline, Start), String> {
        if projects::check(&row.project_path).is_err() {
            // The user chose it in an earlier session
            projects::open(&self.data_dir, &row.project_path).map_err(|_| "Its folder cannot be found")?;
        }
        projects::check_trusted(&row.project_path)?;
        let (path, pipeline) = pipelines::load_by_id(&row.project_path, &row.pipeline_id)?;
        let start = nodes::start_of(&pipeline)?.ok_or("Nothing in this pipeline says when it starts any more")?;
        Ok((path, pipeline, start))
    }

    async fn check_time(&self, one: &mut Armed, late_counts: bool, now: DateTime<Utc>) {
        let Some(due) = one.next().filter(|due| *due <= now) else { return };
        let is_late = now - due > LATE;
        // From one time to the next, whatever this check is late by
        one.row.checked_at = if is_late { now } else { due };
        if !is_late || late_counts {
            self.fire(one, How { by: Some(Cause::Schedule), ..Default::default() }, now).await;
        }
        self.save(one).await;
    }

    async fn check_files(&self, one: &mut Armed, patterns: &[String], now: DateTime<Utc>) {
        // What a run changes must not start another one, which would never end
        let (asked, busy) = self.engine.activity(&one.row.project_path).await;
        one.stale |= busy || asked != one.asked;
        one.asked = asked;
        if busy {
            return;
        }
        let stale = std::mem::take(&mut one.stale);
        let watch = one.watch.take();
        if watch.as_ref().is_some_and(|w| !stale && !w.is_ready()) {
            one.watch = watch;
            return;
        }
        let (project, patterns) = (PathBuf::from(&one.row.project_path), patterns.to_vec());
        let looked = tokio::task::spawn_blocking(move || match watch {
            Some(mut watch) => watch.changes().map(|files| (watch, files)),
            None => Watch::new(&project, &patterns).map(|watch| (watch, Vec::new())),
        });
        match looked.await.unwrap_or_else(|e| Err(e.to_string())) {
            Ok((watch, mut files)) => {
                one.watch = Some(watch);
                if stale || files.is_empty() {
                    return;
                }
                files.truncate(MAX_FILES);
                self.fire(one, How { by: Some(Cause::Files), files, ..Default::default() }, now).await;
                self.save(one).await;
            }
            // Tried again later, like a file that cannot be read
            Err(e) => (one.file, one.problem) = (None, Some(e)),
        }
    }

    async fn fire(&self, one: &mut Armed, how: How, now: DateTime<Utc>) {
        let Some(pipeline) = one.pipeline.clone() else { return };
        let project_path = one.row.project_path.clone();
        let started = if self.engine.is_busy(&project_path, &pipeline).await {
            Err("the run before was not over".to_string())
        } else {
            let cli_path = self.cli_path.lock().unwrap_or_else(|e| e.into_inner()).clone();
            self.engine.start(Request { pipeline, inputs: Default::default(), cli_path, project_path, how }).await
        };
        match started {
            Ok(_) => (one.row.last_run_at, one.missed) = (Some(now), None),
            Err(why) => {
                log::warn!("{} did not start by itself: {}", one.row.pipeline_id, why);
                one.missed = Some(Missed { at: now, why });
            }
        }
    }

    async fn save(&self, one: &Armed) {
        if let Err(e) = db::save_trigger(&self.engine.pool, &one.row).await {
            log::error!("{}", e);
        }
    }
}
