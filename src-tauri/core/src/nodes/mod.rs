//! The kinds of nodes. Each one describes itself and does its own work: the engine and the
//! interface know none of them by name.
//!
//! To add one: write its file here, and add it to `all`.

mod ai_task;
mod approval;
mod comment;
mod condition;
mod git;
mod http;
mod llm;
mod merge;
mod parallel;
mod repeat;
mod shell;
mod sub_pipeline;
mod trigger;
mod wait;

pub use repeat::split_items;

use crate::formats;
use crate::pipelines::{Pipeline, PipelineNode};
use crate::process::Outcome;
use crate::rules::Test;
use crate::schedule::Start;
use crate::step::Step;
use serde::Serialize;
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

pub type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait NodeKind: Send + Sync {
    fn manifest(&self) -> &Manifest;

    /// Is this node ready to run? Asked before a run starts.
    fn check(&self, _node: &PipelineNode, _project_path: &str) -> Result<(), String> {
        Ok(())
    }

    /// Ways out of this node, when its result decides which one is taken. None: a single one.
    fn exits(&self, _node: &PipelineNode) -> Vec<Exit> {
        Vec::new()
    }

    /// What starts the pipeline without the user, if this node is there to say it.
    fn start(&self, _node: &PipelineNode) -> Result<Option<Start>, String> {
        Ok(None)
    }

    /// What the step has to do. If it is the same as in a previous run, its result is too.
    fn task(&self, step: &Step) -> String {
        step.text()
    }

    /// Do the work, once. The engine takes care of the rest: attempts, state, history, cost.
    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome>;
}

/// A way out of a node. It is taken when the result of the node is its name.
pub struct Exit {
    /// What links refer to: it survives a change of name.
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Does something by itself.
    Step,
    /// Runs other steps.
    Group,
    /// Does nothing.
    Note,
}

/// Everything there is to know about a kind of node, for the engine and for the interface.
#[derive(Debug, Clone, Serialize)]
pub struct Manifest {
    /// Its name in the files. Never change it.
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// The same for the simple mode.
    pub friendly_label: &'static str,
    pub friendly_description: &'static str,
    pub icon: &'static str,
    pub advanced: bool,
    pub role: Role,
    pub has_children: bool,
    /// Runs its children several times.
    pub repeats: bool,
    /// Uses a model: it has a cost, and its result can be kept.
    pub ai: bool,
    /// Continues the Claude conversation of the step before.
    pub talks: bool,
    /// Its instructions are a command.
    pub commands: bool,
    /// Trying again after a failure makes sense.
    pub retries: bool,
    /// Its result is the answer of the user.
    pub asks: bool,
    /// Says when the pipeline starts. One is enough.
    pub starts: bool,
    /// Links can arrive at it.
    pub entry: bool,
    /// Links can start from it.
    pub exit: bool,
    /// Results it always gives besides its output, as `{output.step.name}`. Some fields add others.
    pub results: &'static [&'static str],
    pub fields: Vec<Field>,
    /// For the AI that writes pipelines. Empty: it does not use this kind.
    #[serde(skip)]
    pub how_to_use: &'static str,
}

impl Manifest {
    fn new(kind: &'static str) -> Self {
        Self {
            kind,
            label: kind,
            description: "",
            friendly_label: kind,
            friendly_description: "",
            icon: kind,
            advanced: false,
            role: Role::Step,
            has_children: false,
            repeats: false,
            ai: false,
            talks: false,
            commands: false,
            retries: false,
            asks: false,
            starts: false,
            entry: true,
            exit: true,
            results: &[],
            fields: Vec::new(),
            how_to_use: "",
        }
    }

    /// Can a result be given in its place? Not an agreement, which only the user gives.
    pub fn takes_sample(&self) -> bool {
        self.role == Role::Step && !self.asks
    }

    /// Can it give results that have a name?
    pub fn names_results(&self) -> bool {
        let names = |f: &Field| matches!(f.input, Input::Pairs { gives: true } | Input::Shape { .. });
        !self.results.is_empty() || self.fields.iter().any(names)
    }
}

/// A setting that the interface lets the user change.
#[derive(Debug, Clone, Serialize)]
pub struct Field {
    /// Property of the node in its file: `instructions`, or `config.<name>` for a new one.
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub placeholder: &'static str,
    pub input: Input,
    pub required: bool,
    pub advanced: bool,
    /// What a new node starts with.
    #[serde(skip_serializing_if = "serde_json::Value::is_null")]
    pub initial: serde_json::Value,
    /// Only makes sense when this other setting has one of these values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only: Option<(&'static str, &'static [&'static str])>,
    /// Only makes sense with a model of Claude.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub claude: bool,
    /// Its value says enough on the canvas, without its label.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub plain: bool,
}

impl Field {
    fn new(key: &'static str, label: &'static str, input: Input) -> Self {
        Self { key, label, help: "", placeholder: "", input, required: false, advanced: false, initial: serde_json::Value::Null, only: None, claude: false, plain: false }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Input {
    Text,
    Code,
    /// A short text.
    Line,
    Number { min: f64, max: f64 },
    Switch,
    /// Several short texts.
    List,
    Separator,
    Agent,
    Model,
    /// A model of Claude, or of another service of this computer as `service/model`.
    #[serde(rename = "anymodel")]
    AnyModel,
    Pipeline,
    /// Other steps of the pipeline.
    Steps,
    /// One of these. The first is the usual one, with an empty value.
    Choice { options: Vec<Choice> },
    /// Any number of these.
    Several { options: Vec<Choice> },
    /// A condition.
    Rules { tests: &'static [Test] },
    /// The ways out of the node, each with its condition.
    Branches { tests: &'static [Test], otherwise: Choice },
    /// A value for each variable of the pipeline to call.
    Arguments,
    /// Texts that have a name. `gives`: they are results of the step.
    Pairs { gives: bool },
    /// The parts of an answer: a name, what it holds, and its type.
    Shape { types: Vec<Choice> },
    /// The name of a secret of the project.
    Secret,
}

#[derive(Debug, Clone, Serialize)]
pub struct Choice {
    value: &'static str,
    label: &'static str,
}

fn choice(value: &'static str, label: &'static str) -> Choice {
    Choice { value, label }
}

pub fn all() -> &'static [Box<dyn NodeKind>] {
    static ALL: OnceLock<Vec<Box<dyn NodeKind>>> = OnceLock::new();
    ALL.get_or_init(|| {
        vec![
            Box::new(trigger::trigger()),
            Box::new(ai_task::ai_task()),
            Box::new(llm::llm()),
            Box::new(shell::shell()),
            Box::new(http::http()),
            Box::new(git::git_step()),
            Box::new(condition::condition()),
            Box::new(merge::merge()),
            Box::new(parallel::parallel()),
            Box::new(repeat::repeat()),
            Box::new(approval::approval()),
            Box::new(sub_pipeline::sub_pipeline()),
            Box::new(wait::wait()),
            Box::new(comment::comment()),
            #[cfg(test)]
            Box::new(tests::Crash(Manifest::new("crash"))),
        ]
    })
}

pub fn find(kind: &str) -> Option<&'static dyn NodeKind> {
    all().iter().map(Box::as_ref).find(|k| k.manifest().kind == kind)
}

pub fn is(node: &PipelineNode, role: Role) -> bool {
    find(&node.node_type).is_some_and(|k| k.manifest().role == role)
}

pub fn unknown(kind: &str) -> String {
    format!("this version of AgentFlow does not know the step type '{}'", kind)
}

/// Texts that have a name, in a setting.
fn pairs(node: &PipelineNode, key: &str) -> Result<Vec<(String, String)>, String> {
    let entries = match node.config.get(key) {
        None | Some(serde_json::Value::Null) => return Ok(Vec::new()),
        Some(serde_json::Value::Object(entries)) => entries,
        Some(_) => return Err(format!("its '{}' cannot be read", key)),
    };
    let text = |value: &serde_json::Value| value.as_str().map_or_else(|| value.to_string(), str::to_string);
    Ok(entries.iter().map(|(name, value)| (name.clone(), text(value))).collect())
}

/// Can other steps write `{output.step.name}`?
fn check_result_name(name: &str) -> Result<(), String> {
    let valid = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-');
    valid.then_some(()).ok_or_else(|| format!("'{}' cannot be the name of a result: use letters, digits, - and _", name))
}

/// The name of a way out of this node.
pub fn exit_name(node: &PipelineNode, id: &str) -> Option<String> {
    find(&node.node_type)?.exits(node).into_iter().find(|e| e.id == id).map(|e| e.name)
}

fn starts(node: &PipelineNode) -> bool {
    find(&node.node_type).is_some_and(|k| k.manifest().starts)
}

/// What starts this pipeline without the user.
pub fn start_of(pipeline: &Pipeline) -> Result<Option<Start>, String> {
    let node = pipeline.nodes.iter().find(|n| starts(n));
    node.and_then(|n| Some(find(&n.node_type)?.start(n))).unwrap_or(Ok(None))
}

/// Can this pipeline run? Every problem at once.
pub fn check(pipeline: &Pipeline, project_path: &str) -> Result<(), String> {
    formats::check(pipeline)?;
    let problem = |node: &PipelineNode| {
        let checked = match find(&node.node_type) {
            Some(kind) => kind.check(node, project_path),
            None => Err(unknown(&node.node_type)),
        };
        checked.err().map(|why| format!("  \"{}\": {}", node.name, why))
    };
    let mut problems: Vec<String> = pipeline.nodes.iter().filter_map(problem).collect();
    for extra in pipeline.nodes.iter().filter(|n| starts(n)).skip(1) {
        problems.push(format!("  \"{}\": another step already says when the pipeline starts", extra.name));
    }
    // Such a link would never be followed, and nothing would say why.
    for link in &pipeline.edges {
        let (Some(output), Some(node)) = (&link.output, pipeline.nodes.iter().find(|n| n.id == link.from)) else { continue };
        if find(&node.node_type).is_some() && exit_name(node, output).is_none() {
            problems.push(format!("  \"{}\": a link starts from a branch that does not exist ('{}')", node.name, output));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("This pipeline cannot run yet:\n{}", problems.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bug in the code of a node.
    pub struct Crash(pub Manifest);
    impl NodeKind for Crash {
        fn manifest(&self) -> &Manifest {
            &self.0
        }
        fn run<'a>(&'a self, _: &'a Step) -> Boxed<'a, Outcome> {
            panic!("test of a bug in the engine")
        }
    }

    #[test]
    fn every_field_exists_in_the_files() {
        let empty = serde_json::json!({"id": "a", "name": "a", "type": "x", "position": {"x": 0, "y": 0}});
        for kind in all() {
            let manifest = kind.manifest();
            assert_eq!(all().iter().filter(|k| k.manifest().kind == manifest.kind).count(), 1);
            for field in &manifest.fields {
                if field.key.starts_with("config.") {
                    continue;
                }
                let values = [serde_json::json!("1"), serde_json::json!(1), serde_json::json!(["1"]), serde_json::json!(true)];
                let kept = values.iter().any(|value| {
                    let mut node = empty.clone();
                    node[field.key] = value.clone();
                    let node: Result<PipelineNode, _> = serde_json::from_value(node);
                    node.is_ok_and(|n| serde_json::to_value(n).unwrap()[field.key] == *value)
                });
                assert!(kept, "{}: {} is not a property of a node", manifest.kind, field.key);
            }
        }
    }

    /// The tests of the interface use a copy of the list, which has to be the real one.
    /// To write it again: `UPDATE_NODE_TYPES=1 cargo test -p agentflow-core interface`.
    #[test]
    fn the_interface_is_tested_with_the_real_list() {
        let copy = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/lib/nodeTypes.fixture.json");
        let list: Vec<_> = all().iter().map(|k| k.manifest()).filter(|m| m.kind != "crash").collect();
        let expected = serde_json::to_string_pretty(&list).unwrap() + "\n";
        if std::env::var_os("UPDATE_NODE_TYPES").is_some() {
            std::fs::write(&copy, &expected).unwrap();
        }
        let found = std::fs::read_to_string(&copy).unwrap().replace("\r\n", "\n");
        assert!(found == expected, "the list changed: see the comment of this test");
    }
}
