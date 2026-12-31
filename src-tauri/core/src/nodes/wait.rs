//! Waits before going on, for example until a deployed service has started.

use super::{Boxed, Field, Input, Manifest, NodeKind};
use crate::pipelines::PipelineNode;
use crate::process::Outcome;
use crate::step::Step;
use std::time::Duration;

const MAX_SECONDS: f64 = 86_400.0;

pub struct Wait(Manifest);

fn seconds(text: &str) -> Result<f64, String> {
    let seconds = text.trim().parse::<f64>().ok().filter(|s| (0.0..=MAX_SECONDS).contains(s));
    seconds.ok_or_else(|| format!("'{}' is not a number of seconds between 0 and {}", text, MAX_SECONDS))
}

impl NodeKind for Wait {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn check(&self, node: &PipelineNode, _: &str) -> Result<(), String> {
        match node.config.get("seconds") {
            None | Some(serde_json::Value::Null) => Err("no duration chosen".into()),
            Some(serde_json::Value::Number(n)) => seconds(&n.to_string()).map(drop),
            // May hold a variable: only known when it runs.
            Some(_) => Ok(()),
        }
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            match seconds(&step.setting("seconds").unwrap_or_default()) {
                Ok(seconds) => {
                    step.log(format!("Waiting {}s", seconds));
                    step.sleep(Duration::from_secs_f64(seconds)).await
                }
                Err(e) => step.refuse(e),
            }
        })
    }
}

pub fn wait() -> Wait {
    Wait(Manifest {
        label: "Wait",
        friendly_label: "Wait",
        description: "Wait for a given time",
        friendly_description: "Wait a moment before the next step",
        icon: "clock",
        fields: vec![Field {
            required: true,
            help: "Up to 24 hours",
            ..Field::new("config.seconds", "Seconds", Input::Number { min: 0.0, max: MAX_SECONDS })
        }],
        how_to_use: "Waits before the next step. Put the number of seconds in \"config\": {\"seconds\": 30}.",
        ..Manifest::new("wait")
    })
}
