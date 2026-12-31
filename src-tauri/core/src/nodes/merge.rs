//! Where branches meet again: `merge`. Whichever was taken, the next steps read one result.

use super::{choice, Boxed, Field, Input, Manifest, NodeKind};
use crate::engine::NodeStatus;
use crate::process::Outcome;
use crate::step::Step;

pub struct Merge(Manifest);

impl NodeKind for Merge {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    /// What it brings together is what makes it different from a previous run.
    fn task(&self, step: &Step) -> String {
        gather(step)
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            step.log(format!("{} results to bring together", step.sources().len()));
            Outcome::new(NodeStatus::Success, gather(step))
        })
    }
}

fn gather(step: &Step) -> String {
    let results = step.sources();
    match step.setting("gather").as_deref() {
        Some("list") => serde_json::json!(results).to_string(),
        Some("first") => results.into_iter().next().unwrap_or_default(),
        _ => results.join("\n\n"),
    }
}

pub fn merge() -> Merge {
    Merge(Manifest {
        label: "Merge",
        friendly_label: "Bring Together",
        description: "Bring branches back together",
        friendly_description: "Continue once the different paths are done",
        icon: "merge",
        fields: vec![Field {
            help: "Branches that were not taken give nothing.",
            ..Field::new("config.gather", "Its result is", Input::Choice {
                options: vec![
                    choice("", "All results, one after the other"),
                    choice("list", "All results, as a JSON list"),
                    choice("first", "The first result only"),
                ],
            })
        }],
        how_to_use: "Put it where the branches of a condition meet again: its result is that of the branches that ran. \"config\": {\"gather\": \"\" (all), \"list\" (JSON) or \"first\"}.",
        ..Manifest::new("merge")
    })
}
