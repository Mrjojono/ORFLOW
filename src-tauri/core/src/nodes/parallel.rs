//! Runs its children at the same time.

use super::{Boxed, Field, Input, Manifest, NodeKind, Role};
use crate::engine::NodeStatus;
use crate::process::Outcome;
use crate::step::Step;

pub struct Parallel(Manifest);

impl NodeKind for Parallel {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            let done = step.run_children(step.context.clone(), false).await;
            let outcome = if done.failed() {
                Outcome::new(NodeStatus::Failed, "Parallel group failed")
            } else {
                Outcome::new(NodeStatus::Success, "Parallel group completed")
            };
            step.keep(done);
            outcome
        })
    }
}

pub fn parallel() -> Parallel {
    Parallel(Manifest {
        label: "Parallel",
        friendly_label: "Parallel Group",
        description: "Run children simultaneously",
        friendly_description: "Run multiple steps at the same time",
        icon: "layers",
        advanced: true,
        role: Role::Group,
        has_children: true,
        fields: vec![Field { help: "They run at the same time", ..Field::new("children", "Steps to run together", Input::Steps) }],
        how_to_use: "A group node whose \"children\" array lists node IDs that run concurrently.",
        ..Manifest::new("parallel")
    })
}
