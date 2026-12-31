//! Waits for the user to approve or reject.

use super::{choice, Boxed, Field, Input, Manifest, NodeKind};
use crate::process::Outcome;
use crate::step::{Ask, Step};

pub struct Approval(Manifest);

impl NodeKind for Approval {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(step.ask(Ask {
            limit: step.limit(),
            message: Some(step.text()).filter(|t| !t.trim().is_empty()),
            comment: true,
            silence_approves: step.setting("no_answer").as_deref() == Some("approve"),
            ..Default::default()
        }))
    }
}

pub fn approval() -> Approval {
    Approval(Manifest {
        label: "Approval Gate",
        friendly_label: "Wait for Approval",
        description: "Pause for manual approval",
        friendly_description: "Pause and wait for you to approve before continuing",
        icon: "shield",
        asks: true,
        fields: vec![
            Field { help: "Shown with the question. The comment typed with the answer is the result of this step.", ..Field::new("instructions", "What to check before approving", Input::Text) },
            Field {
                help: "When the time limit below is over.",
                ..Field::new("config.no_answer", "Without an answer", Input::Choice {
                    options: vec![choice("", "Reject"), choice("approve", "Approve")],
                })
            },
        ],
        how_to_use: "Pauses for human approval before continuing. \"instructions\" says what to check. The comment of the user is its result, also after a rejection.",
        ..Manifest::new("approval-gate")
    })
}
