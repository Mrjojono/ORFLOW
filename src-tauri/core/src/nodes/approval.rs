//! Waits for the user to approve or reject.

use super::{Boxed, Field, Input, Manifest, NodeKind};
use crate::process::Outcome;
use crate::step::Step;

pub struct Approval(Manifest);

impl NodeKind for Approval {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(step.ask(step.limit(), serde_json::json!({})))
    }
}

pub fn approval() -> Approval {
    Approval(Manifest {
        label: "Approval Gate",
        friendly_label: "Wait for Approval",
        description: "Pause for manual approval",
        friendly_description: "Pause and wait for you to approve before continuing",
        icon: "approval-gate",
        asks: true,
        fields: vec![Field::new("instructions", "What to check before approving", Input::Text)],
        how_to_use: "Pauses for human approval before continuing.",
        ..Manifest::new("approval-gate")
    })
}
