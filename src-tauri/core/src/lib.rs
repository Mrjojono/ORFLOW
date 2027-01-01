//! The engine of AgentFlow: pipelines, their files and their execution. It knows nothing of
//! windows: an app gives it a database and receives its events.

pub mod brief;
pub mod db;
pub mod engine;
pub mod files;
pub mod formats;
pub mod graph;
pub mod how;
pub mod journal;
pub mod migrations;
pub mod models;
pub mod nodes;
pub mod pipelines;
pub mod policy;
pub mod process;
pub mod projects;
pub mod providers;
pub mod rules;
pub mod runner;
pub mod runtimes;
pub mod schedule;
pub mod secrets;
pub mod shell;
pub mod step;
pub mod tasks;
pub mod text;
pub mod triggers;
pub mod watch;
pub mod work;
