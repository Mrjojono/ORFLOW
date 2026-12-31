//! Runs another pipeline of the project.

use super::{Boxed, Field, Input, Manifest, NodeKind, Role};
use crate::engine::NodeStatus;
use crate::formats;
use crate::graph;
use crate::pipelines::{check_called, load_called, PipelineNode};
use crate::process::Outcome;
use crate::runner::{run_graph, Context, Done, Scope};
use crate::step::Step;
use std::sync::Arc;

pub struct SubPipeline(Manifest);

fn chosen(node: &PipelineNode) -> Option<&str> {
    node.pipeline_ref.as_deref().filter(|r| !r.is_empty())
}

impl NodeKind for SubPipeline {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn check(&self, node: &PipelineNode, project_path: &str) -> Result<(), String> {
        check_called(project_path, chosen(node).ok_or("no pipeline selected")?)
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            let sub = match open(step) {
                Ok(sub) => sub,
                Err(e) => return step.refuse(e),
            };
            let inner = Context {
                variables: sub.pipeline.variables.clone(),
                default_model: sub.pipeline.default_model.clone(),
                key_prefix: format!("{}{}/", step.context.key_prefix, step.node.id),
                deadline: step.context.deadline,
                reuse: step.context.reuse,
                ..Default::default()
            };
            let members = graph::top_level(&sub.pipeline, &sub.parents);
            let inside = run_graph(&step.run, &sub, &members, inner, false).await;
            let name = &sub.pipeline.name;
            let outcome = if inside.failed() {
                Outcome::new(NodeStatus::Failed, format!("Sub-pipeline '{}' failed", name))
            } else {
                Outcome::new(NodeStatus::Success, format!("Sub-pipeline '{}' completed", name))
            };
            // Its steps have their own names: the outside only sees what it cost.
            step.keep(Done { cost: inside.cost, fresh: inside.fresh, ..Default::default() });
            outcome
        })
    }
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
        fields: vec![Field { required: true, help: "All of its steps run, then this one is over", ..Field::new("pipeline_ref", "Pipeline to run", Input::Pipeline) }],
        how_to_use: "Calls another pipeline by name via \"pipeline_ref\".",
        ..Manifest::new("sub-pipeline")
    })
}
