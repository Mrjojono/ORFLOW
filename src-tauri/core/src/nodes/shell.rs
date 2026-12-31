//! Runs a command: `shell`, and `git` which only differs by its name.

use super::{Boxed, Field, Input, Manifest, NodeKind};
use crate::process::Outcome;
use crate::step::Step;

pub struct Shell(Manifest);

impl NodeKind for Shell {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            match step.script().await {
                Ok(command) => step.execute(command, None, false).await,
                Err(refused) => refused,
            }
        })
    }
}

fn command_field(label: &'static str, placeholder: &'static str) -> Field {
    Field { required: true, placeholder, ..Field::new("instructions", label, Input::Code) }
}

pub fn shell() -> Shell {
    Shell(Manifest {
        label: "Shell",
        friendly_label: "Run Command",
        description: "Execute a shell command",
        friendly_description: "Run a command on your computer",
        icon: "terminal",
        commands: true,
        retries: true,
        fields: vec![command_field("Command to run", "e.g., npm test")],
        how_to_use: "Run a shell command. Put the command in \"instructions\".",
        ..Manifest::new("shell")
    })
}

pub fn git() -> Shell {
    Shell(Manifest {
        label: "Git",
        friendly_label: "Git Action",
        description: "Run a git operation",
        friendly_description: "Run a git operation",
        icon: "git",
        commands: true,
        retries: true,
        fields: vec![command_field("Git command", "e.g., git add -A && git commit")],
        how_to_use: "Run a git command. Put the command in \"instructions\" (e.g., \"git add . && git commit -m 'message'\").",
        ..Manifest::new("git")
    })
}
