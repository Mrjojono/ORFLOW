//! Runs its children once per item, in order: `loop`.

use super::{Boxed, Field, Input, Manifest, NodeKind, Role};
use crate::db;
use crate::engine::NodeStatus;
use crate::nodes;
use crate::process::Outcome;
use crate::runner::{Context, Done};
use crate::step::Step;
use std::time::{Duration, Instant};

const DEFAULT_ITEMS: u32 = 100;
const MAX_ITEMS: u32 = 1000;

pub struct Loop(Manifest);

impl NodeKind for Loop {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(run(step))
    }
}

async fn run(step: &Step) -> Outcome {
    let Step { node, context, .. } = step;
    let all = split_items(&step.text(), node.loop_separator.as_deref());
    let count = all.len().min(node.max_iterations.unwrap_or(DEFAULT_ITEMS).min(MAX_ITEMS) as usize);
    if all.len() > count {
        step.log(format!("Only the first {} of {} items will run (limit of this loop)", count, all.len()));
    }
    log_estimate(step, count).await;

    let limit = |secs: Option<u64>| secs.map(|s| Instant::now() + Duration::from_secs(s));
    let loop_deadline = limit(node.loop_timeout);
    let mut done = Done::default();
    let mut current = Context { default_model: node.loop_model.clone().or(context.default_model.clone()), ..context.clone() };
    let mut failed_at = None;
    for (i, item) in all.iter().take(count).enumerate() {
        if step.is_cancelled() {
            break;
        }
        step.log(format!("--- Loop iteration {}/{}: {} ---", i + 1, count, item));
        current.variables.insert("LOOP_ITEM".into(), item.clone());
        current.variables.insert("LOOP_INDEX".into(), i.to_string());
        current.variables.insert("LOOP_COUNT".into(), count.to_string());
        current.key_prefix = format!("{}{}[{}]/", context.key_prefix, node.id, i);
        current.iteration = Some((node.id.clone(), i as u32));
        current.deadline = [context.deadline, loop_deadline, limit(node.timeout)].into_iter().flatten().min();

        let iteration = step.run_children(current.clone(), true).await;
        let failed = iteration.failed();
        done.cost += iteration.cost;
        done.fresh |= iteration.fresh;
        current.reuse &= !iteration.fresh;
        done.outputs.extend(iteration.outputs);
        for (id, result) in &iteration.results {
            if result.status == NodeStatus::Success && !result.output.is_empty() {
                let gathered = done.outputs.entry(format!("{}_all", id)).or_default();
                if !gathered.is_empty() {
                    gathered.push('\n');
                }
                gathered.push_str(&result.output);
            }
        }
        done.results.extend(iteration.results);
        current.outputs.extend(done.outputs.clone());
        if failed {
            failed_at = Some(i + 1);
            break;
        }
    }
    step.keep(done);
    match failed_at {
        Some(i) => Outcome::new(NodeStatus::Failed, format!("Loop stopped by a failure at item {}/{}", i, count)),
        None => Outcome::new(NodeStatus::Success, format!("Loop completed: {} items", count)),
    }
}

async fn log_estimate(step: &Step, items: usize) {
    let is_ai = |id: &&String| {
        let kind = step.scope.nodes.get(*id).and_then(|n| nodes::find(&n.node_type));
        kind.is_some_and(|k| k.manifest().ai)
    };
    let children = step.children();
    let ai_children = children.iter().filter(is_ai).count();
    if ai_children == 0 || items == 0 {
        return;
    }
    let Ok(Some(average)) = db::get_avg_ai_step_cost(&step.run.pool, step.project_path()).await else { return };
    let estimate = average * (items * ai_children) as f64;
    step.log(format!(
        "Estimated loop cost: ${:.2} ({} items x {} AI children x ${:.4} avg/step)",
        estimate, items, ai_children, average
    ));
    if let Some(limit) = step.scope.pipeline.max_cost_usd.filter(|limit| estimate > *limit) {
        step.log(format!("Estimated cost ${:.2} exceeds budget limit ${:.2}", estimate, limit));
    }
}

fn separator(name: &str) -> &str {
    match name {
        "" | "newline" => "\n",
        "comma" => ",",
        "space" => " ",
        "tab" => "\t",
        custom => custom,
    }
}

/// Items of a loop, trimmed, without the empty ones.
pub fn split_items(source: &str, separator_name: Option<&str>) -> Vec<String> {
    source
        .split(separator(separator_name.unwrap_or("newline")))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn repeat() -> Loop {
    Loop(Manifest {
        label: "Loop",
        friendly_label: "Repeat",
        description: "Run children for each item of a list",
        friendly_description: "Repeat steps for each item in a list",
        icon: "repeat",
        advanced: true,
        role: Role::Group,
        has_children: true,
        repeats: true,
        fields: vec![
            Field { required: true, placeholder: "{output.previous-step}, or one item per line", ..Field::new("instructions", "Items to repeat for", Input::Text) },
            Field { help: "They run once per item. The current one is $LOOP_ITEM.", ..Field::new("children", "Steps to repeat", Input::Steps) },
            Field { advanced: true, ..Field::new("loop_separator", "Items are separated by", Input::Separator) },
            Field { advanced: true, help: "100 if empty. The items after that are ignored.", ..Field::new("max_iterations", "Maximum items", Input::Number { min: 1.0, max: MAX_ITEMS as f64 }) },
            Field { advanced: true, placeholder: "No limit", ..Field::new("loop_timeout", "Time limit for the whole loop (seconds)", Input::Number { min: 1.0, max: 86_400.0 }) },
            Field { advanced: true, ..Field::new("loop_model", "Model for the AI steps inside", Input::Model) },
        ],
        how_to_use: "Repeats the nodes listed in \"children\" for each line of \"instructions\". The current item is $LOOP_ITEM.",
        ..Manifest::new("loop")
    })
}
