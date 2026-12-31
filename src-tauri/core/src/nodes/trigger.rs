//! Says when the pipeline starts. What it gives tells why it did.
//!
//! The file only holds the wish: whether the pipeline really starts by itself is decided by the
//! user on each computer, see `triggers`.

use super::{choice, Boxed, Field, Input, Manifest, NodeKind};
use crate::engine::NodeStatus;
use crate::how::Cause;
use crate::pipelines::PipelineNode;
use crate::process::Outcome;
use crate::schedule::{Start, Times};
use crate::step::Step;
use crate::watch;
use chrono::{Duration, NaiveTime, Weekday};
use std::collections::BTreeMap;

const MAX_COUNT: f64 = 1440.0;
const TIMED: &[&str] = &["day", "hours", "minutes"];
const WHEN: &str = "config.when";

pub struct Trigger(Manifest);

fn text<'a>(node: &'a PipelineNode, key: &str) -> &'a str {
    node.config.get(key).and_then(|v| v.as_str()).unwrap_or("").trim()
}

fn read(node: &PipelineNode) -> Result<Option<Start>, String> {
    let late = text(node, "missed") == "run";
    let every = |unit: fn(i64) -> Duration| {
        let count = node.config.get("count").and_then(|v| v.as_i64().or_else(|| v.as_str()?.trim().parse().ok()));
        let count = count.filter(|n| (1..=MAX_COUNT as i64).contains(n));
        count.map(|n| Some(Start::Times { times: Times::Every(unit(n)), late })).ok_or("choose how often it starts")
    };
    match text(node, "when") {
        "" => Ok(None),
        "hours" => Ok(every(Duration::hours)?),
        "minutes" => Ok(every(Duration::minutes)?),
        "day" => {
            let time = text(node, "at");
            let time = NaiveTime::parse_from_str(time, "%H:%M").map_err(|_| format!("'{}' is not a time: write 09:30", time))?;
            let days = match node.config.get("days") {
                None | Some(serde_json::Value::Null) => Vec::new(),
                Some(days) => {
                    let names: Vec<String> = serde_json::from_value(days.clone()).map_err(|_| "its days cannot be read")?;
                    let days = names.iter().map(|d| d.parse::<Weekday>().map_err(|_| format!("'{}' is not a day", d)));
                    days.collect::<Result<_, _>>()?
                }
            };
            Ok(Some(Start::Times { times: Times::At { time, days }, late }))
        }
        "files" => {
            let patterns: Vec<String> = text(node, "paths").lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
            if patterns.is_empty() {
                return Err("choose the files to watch".into());
            }
            watch::check(&patterns)?;
            Ok(Some(Start::Files(patterns)))
        }
        other => Err(format!("it does not know how to start on '{}'", other)),
    }
}

impl NodeKind for Trigger {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn check(&self, node: &PipelineNode, _: &str) -> Result<(), String> {
        read(node).map(drop)
    }

    fn start(&self, node: &PipelineNode) -> Result<Option<Start>, String> {
        read(node)
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            let how = step.how();
            let now = chrono::Local::now();
            let (by, said) = match how.by {
                None => ("user", "Started by hand".to_string()),
                Some(Cause::Schedule) => ("schedule", "Started at the time that was set".into()),
                Some(Cause::Files) => ("files", format!("Started by a change in:\n{}", how.files.join("\n"))),
            };
            step.log(&said);
            let results = [
                ("started_by", by.to_string()),
                ("date", now.format("%Y-%m-%d").to_string()),
                ("time", now.format("%H:%M").to_string()),
                ("files", how.files.join("\n")),
            ];
            let results = BTreeMap::from(results.map(|(name, value)| (name.to_string(), value)));
            Outcome { results, ..Outcome::new(NodeStatus::Success, said) }
        })
    }
}

pub fn trigger() -> Trigger {
    let days = [("mon", "Mon"), ("tue", "Tue"), ("wed", "Wed"), ("thu", "Thu"), ("fri", "Fri"), ("sat", "Sat"), ("sun", "Sun")];
    let only = |key, label, input, values| Field { only: Some((WHEN, values)), plain: true, ..Field::new(key, label, input) };
    Trigger(Manifest {
        label: "Trigger",
        friendly_label: "When to Start",
        description: "Start at a set time or when files change",
        friendly_description: "Choose when this pipeline starts",
        icon: "zap",
        entry: false,
        starts: true,
        results: &["started_by", "date", "time", "files"],
        fields: vec![
            Field {
                plain: true,
                ..Field::new(WHEN, "Start", Input::Choice {
                    options: vec![
                        choice("", "Only when I press Run"),
                        choice("day", "At a set time"),
                        choice("hours", "Every few hours"),
                        choice("minutes", "Every few minutes"),
                        choice("files", "When files change"),
                    ],
                })
            },
            Field { required: true, placeholder: "09:30", help: "In the time of this computer, from 00:00 to 23:59", ..only("config.at", "Time", Input::Line, &["day"]) },
            Field { help: "None chosen: every day", ..only("config.days", "Days", Input::Several { options: days.map(|(v, l)| choice(v, l)).to_vec() }, &["day"]) },
            Field { required: true, ..only("config.count", "How many between two starts", Input::Number { min: 1.0, max: MAX_COUNT }, &["hours", "minutes"]) },
            Field {
                plain: false,
                advanced: true,
                help: "The app was closed, or the computer asleep",
                ..only("config.missed", "If that time was missed", Input::Choice {
                    options: vec![choice("", "Wait for the next one"), choice("run", "Start as soon as possible")],
                }, TIMED)
            },
            Field {
                required: true,
                placeholder: "src/**/*.ts\ndocs/*.md",
                help: "One per line. ** goes through folders. Files that git ignores do not count, and neither does what changes while a pipeline of this project runs.",
                ..only("config.paths", "Files to watch", Input::Code, &["files"])
            },
        ],
        how_to_use: "The first step, at most one, only if the user says when the pipeline must start. \"config\": {\"when\": \"day\", \"at\": \"09:30\", \"days\": [\"mon\"]}, or {\"when\": \"hours\", \"count\": 2}, or \"minutes\", or {\"when\": \"files\", \"paths\": \"src/**/*.ts\"}. {output.<this node>.files} lists the files that changed.",
        ..Manifest::new("trigger")
    })
}
