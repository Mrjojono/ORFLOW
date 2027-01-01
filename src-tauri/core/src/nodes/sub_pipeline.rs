//! Runs another pipeline of the project.

use super::{Boxed, Field, Input, Manifest, NodeKind, Role};
use crate::engine::NodeStatus;
use crate::formats;
use crate::graph;
use crate::pipelines::{load_called, Pipeline, PipelineNode};
use crate::process::Outcome;
use crate::runner::{run_graph, Context, Done, Scope};
use crate::step::{resolve, Step};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

pub struct SubPipeline(Manifest);

fn chosen(node: &PipelineNode) -> Option<&str> {
    node.pipeline_ref.as_deref().filter(|r| !r.is_empty())
}

/// Values for the variables of the called pipeline, as they are written in the step.
fn arguments(node: &PipelineNode, called: &Pipeline) -> Result<BTreeMap<String, String>, String> {
    let Some(given) = node.config.get("inputs").filter(|v| !v.is_null()) else { return Ok(BTreeMap::new()) };
    let given: BTreeMap<String, serde_json::Value> =
        serde_json::from_value(given.clone()).map_err(|e| format!("its values cannot be read: {}", e))?;
    if let Some(unknown) = given.keys().find(|name| !called.variables.contains_key(*name)) {
        return Err(format!("'{}' has no variable called '{}'", called.name, unknown));
    }
    let text = |value| match value {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    };
    Ok(given.into_iter().map(|(name, value)| (name, text(value))).collect())
}

impl NodeKind for SubPipeline {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn check(&self, node: &PipelineNode, project_path: &str) -> Result<(), String> {
        let called = load_called(project_path, chosen(node).ok_or("no pipeline selected")?)?;
        arguments(node, &called).map(drop)
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            let sub = match open(step) {
                Ok(sub) => sub,
                Err(e) => return step.refuse(e),
            };
            let mut variables = sub.pipeline.variables.clone();
            let given = arguments(&step.node, &sub.pipeline).and_then(|given| {
                given.into_iter().map(|(name, text)| Ok((name, step.resolve(&text)?))).collect::<Result<HashMap<_, _>, String>>()
            });
            let given = match given {
                Ok(given) => given,
                Err(e) => return step.refuse(e),
            };
            let names = given.keys().cloned().collect();
            variables.extend(given);
            let inner = Context {
                variables,
                given: names,
                lane: step.context.lane.clone(),
                default_model: sub.pipeline.default_model.clone(),
                key_prefix: format!("{}{}/", step.context.key_prefix, step.node.id),
                deadline: step.context.deadline,
                reuse: step.context.reuse,
                ..Default::default()
            };
            let members = graph::top_level(&sub.pipeline, &sub.parents);
            let inside = run_graph(&step.run, &sub, &members, inner.clone(), false).await;
            let name = &sub.pipeline.name;
            // Its steps have their own names: the outside only sees what it cost, and what it gives.
            let mut done = Done { cost: inside.cost, fresh: inside.fresh, ..Default::default() };
            let outcome = if let Some(problem) = inside.problem() {
                let what = if problem == NodeStatus::Failed { "failed" } else { "was stopped" };
                Outcome::new(problem, format!("Sub-pipeline '{}' {}", name, what))
            } else if sub.pipeline.returns.is_empty() || step.is_cancelled() {
                Outcome::new(NodeStatus::Success, format!("Sub-pipeline '{}' completed", name))
            } else {
                match returned(step, &sub, Context { outputs: inside.outputs, ..inner }) {
                    Ok((whole, outputs)) => {
                        done.outputs = outputs;
                        Outcome::new(NodeStatus::Success, whole)
                    }
                    Err(e) => step.refuse(format!("The result of '{}' cannot be read: {}", name, e)),
                }
            };
            step.keep(done);
            outcome
        })
    }
}

/// What the called pipeline gives: its only result, or all of them as JSON, then each one as
/// `step.name`.
fn returned(step: &Step, sub: &Scope, context: Context) -> Result<(String, HashMap<String, String>), String> {
    let mut results = BTreeMap::new();
    for (name, text) in &sub.pipeline.returns {
        let value = step.run.secrets.hide(&resolve(text, sub, &context)?);
        step.log(format!("{}: {}", name, value));
        results.insert(name, value);
    }
    let whole = match results.values().next() {
        Some(only) if results.len() == 1 => only.clone(),
        _ => serde_json::json!(results).to_string(),
    };
    let mut outputs = HashMap::new();
    for step in [step.node.id.clone(), graph::slug(&step.node.name)] {
        outputs.insert(step.clone(), whole.clone());
        outputs.extend(results.iter().map(|(name, value)| (format!("{}.{}", step, name), value.clone())));
    }
    Ok((whole, outputs))
}

fn open(step: &Step) -> Result<Arc<Scope>, String> {
    let (scope, node) = (&step.scope, &step.node);
    let name = chosen(node).ok_or_else(|| format!("No pipeline selected for sub-pipeline node '{}'", node.name))?;
    let pipeline = load_called(step.project_path(), name)?;
    formats::check(&pipeline)?;
    if formats::upgrade(pipeline.clone(), None).question.is_some() {
        let note = format!("'{}' was made with an older version: open it once to check it", pipeline.name);
        step.run.show_lines(&scope.shown_id(node), vec![note]);
    }
    let mut chain = scope.chain.clone();
    chain.push(pipeline.name.clone());
    if scope.chain.contains(&pipeline.name) {
        return Err(format!("Circular pipeline reference detected: {}", chain.join(" -> ")));
    }
    let mut sub = Scope::new(pipeline, scope.inputs.clone())?;
    sub.chain = chain;
    sub.prefix = format!("{}/", scope.shown_id(node));
    sub.parent = Some(scope.clone());
    Ok(Arc::new(sub))
}

pub fn sub_pipeline() -> SubPipeline {
    SubPipeline(Manifest {
        label: "Sub-pipeline",
        friendly_label: "Run Another Pipeline",
        description: "Call another pipeline",
        friendly_description: "Run a different pipeline as a step",
        icon: "workflow",
        advanced: true,
        role: Role::Group,
        fields: vec![
            Field { required: true, help: "All of its steps run, then this one is over", ..Field::new("pipeline_ref", "Pipeline to run", Input::Pipeline) },
            Field { help: "Its variables. An empty one keeps its usual value.", ..Field::new("config.inputs", "Values to give it", Input::Arguments) },
        ],
        how_to_use: "Calls another pipeline by name via \"pipeline_ref\". \"config\": {\"inputs\": {\"variable\": \"{output.node-1}\"}} gives values to its variables. What it gives back is {output.<this node>.<name>}.",
        ..Manifest::new("sub-pipeline")
    })
}
