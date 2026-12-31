//! A note on the canvas. The flow goes through it.

use super::{Boxed, Field, Input, Manifest, NodeKind, Role};
use crate::engine::NodeStatus;
use crate::process::Outcome;
use crate::step::Step;

pub struct Comment(Manifest);

impl NodeKind for Comment {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn run<'a>(&'a self, _: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async { Outcome::new(NodeStatus::Skipped, "") })
    }
}

pub fn comment() -> Comment {
    Comment(Manifest {
        label: "Comment",
        friendly_label: "Note",
        description: "Annotation, never executed",
        friendly_description: "Add a note to the canvas (does not run)",
        icon: "note",
        role: Role::Note,
        entry: false,
        exit: false,
        fields: vec![Field { placeholder: "Write your note here...", ..Field::new("instructions", "Note", Input::Text) }],
        ..Manifest::new("comment")
    })
}
