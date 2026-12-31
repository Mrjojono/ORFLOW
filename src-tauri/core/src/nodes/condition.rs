//! Chooses which way the run goes on: `condition`.

use super::{choice, Boxed, Exit, Field, Input, Manifest, NodeKind};
use crate::engine::NodeStatus;
use crate::pipelines::PipelineNode;
use crate::process::Outcome;
use crate::rules::{Rules, TESTS};
use crate::step::Step;
use serde::Deserialize;
use std::collections::HashSet;

/// Taken when no branch is.
const ELSE: (&str, &str) = ("else", "Otherwise");

#[derive(Deserialize)]
struct Branch {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(flatten)]
    rules: Rules,
}

fn branches(node: &PipelineNode) -> Result<Vec<Branch>, String> {
    let value = node.config.get("branches").cloned().unwrap_or_else(|| serde_json::json!([]));
    serde_json::from_value(value).map_err(|e| format!("its branches cannot be read: {}", e))
}

pub struct Condition(Manifest);

impl NodeKind for Condition {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn exits(&self, node: &PipelineNode) -> Vec<Exit> {
        let branches = branches(node).unwrap_or_default().into_iter().map(|b| Exit { id: b.id, name: b.name });
        branches.chain([Exit { id: ELSE.0.into(), name: ELSE.1.into() }]).collect()
    }

    fn check(&self, node: &PipelineNode, _: &str) -> Result<(), String> {
        let branches = branches(node)?;
        if branches.is_empty() {
            return Err("no branch to choose from".into());
        }
        // Its result is the name of the branch: two of them must not be taken for each other.
        let (mut ids, mut names) = (HashSet::from([ELSE.0.to_string()]), HashSet::from([ELSE.1.to_lowercase()]));
        for branch in &branches {
            let name = branch.name.trim();
            if name.is_empty() {
                return Err("a branch has no name".into());
            }
            if !ids.insert(branch.id.clone()) || !names.insert(name.to_lowercase()) {
                return Err(format!("two branches are called \"{}\"", name));
            }
            branch.rules.check().map_err(|e| format!("branch \"{}\": {}", name, e))?;
        }
        Ok(())
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async { choose(step).unwrap_or_else(|e| step.refuse(e)) })
    }
}

fn choose(step: &Step) -> Result<Outcome, String> {
    let mut chosen = ELSE.1.to_string();
    for branch in branches(&step.node)? {
        if branch.rules.decide(|text| step.resolve(text), |line| step.log(line))? {
            chosen = branch.name;
            break;
        }
    }
    step.log(format!("Going on with: {}", chosen));
    Ok(Outcome::new(NodeStatus::Success, chosen))
}

pub fn condition() -> Condition {
    let first = serde_json::json!([{ "id": "b1", "name": "Yes", "any": false, "rules": [{ "value": "", "test": "is", "with": "" }] }]);
    Condition(Manifest {
        label: "Condition",
        friendly_label: "Choose a Path",
        description: "Go on with one branch or another",
        friendly_description: "Continue one way or another depending on a result",
        icon: "split",
        fields: vec![Field {
            required: true,
            initial: first,
            help: "The first branch that is true is taken. Capitals do not matter.",
            ..Field::new("config.branches", "Branches", Input::Branches { tests: TESTS, otherwise: choice(ELSE.0, ELSE.1) })
        }],
        how_to_use: "Chooses one way to go on. \"config\": {\"branches\": [{\"id\": \"b1\", \"name\": \"Bug\", \"any\": false, \"rules\": [{\"value\": \"{output.node-1}\", \"test\": \"contains\", \"with\": \"bug\"}]}]}. Tests: is, is_not, contains, contains_not, starts_with, ends_with, empty, not_empty, more, less, at_least, at_most, matches. Each edge that leaves it has \"output\": the id of a branch, or \"else\" when none is true, and no \"condition\".",
        ..Manifest::new("condition")
    })
}
