//! Runs its children several times: once per item of a list, or as long as a condition is
//! true. `loop`.

use super::{choice, Boxed, Field, Input, Manifest, NodeKind, Role};
use crate::db;
use crate::engine::NodeStatus;
use crate::nodes;
use crate::pipelines::PipelineNode;
use crate::process::Outcome;
use crate::rules::{Rules, TESTS};
use crate::runner::{run_graph, Context, Done};
use crate::step::{resolve, Step};
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::task::JoinSet;

const DEFAULT_ITEMS: u32 = 100;
/// Without a list, nothing else says when to stop.
const DEFAULT_TURNS: u32 = 10;
const MAX_ITEMS: u32 = 1000;
const MAX_AT_ONCE: u32 = 10;

const LIST: (&str, &[&str]) = ("config.mode", &[""]);

pub struct Loop(Manifest);

impl NodeKind for Loop {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn check(&self, node: &PipelineNode, _: &str) -> Result<(), String> {
        if follows_condition(node) { Rules::read(node.config.get("while"))?.check() } else { Ok(()) }
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(run(step))
    }
}

fn follows_condition(node: &PipelineNode) -> bool {
    node.config.get("mode").and_then(|m| m.as_str()) == Some("while")
}

/// What decides if there is another turn.
enum Turns {
    Items(Vec<String>),
    While(Rules),
}

async fn run(step: &Step) -> Outcome {
    let Step { node, context, .. } = step;
    let limit = |default: u32| node.max_iterations.unwrap_or(default).min(MAX_ITEMS) as usize;
    let (turns, count) = if follows_condition(node) {
        match Rules::read(node.config.get("while")) {
            Ok(rules) => (Turns::While(rules), limit(DEFAULT_TURNS)),
            Err(e) => return step.refuse(e),
        }
    } else {
        let all = split_items(&step.text(), node.loop_separator.as_deref());
        let count = all.len().min(limit(DEFAULT_ITEMS));
        if all.len() > count {
            step.log(format!("Only the first {} of {} items will run (limit of this loop)", count, all.len()));
        }
        log_estimate(step, count).await;
        (Turns::Items(all), count)
    };
    let at_once = match &turns {
        Turns::Items(_) => step.setting("at_once").and_then(|n| n.trim().parse().ok()).unwrap_or(1).clamp(1, MAX_AT_ONCE),
        Turns::While(_) => 1,
    };

    let after = |secs: Option<u64>| secs.map(|s| step.run.now() + Duration::from_secs(s));
    let loop_deadline = after(node.loop_timeout);
    let children = step.children();
    step.run.forget_lanes(&step.scope, &node.id);
    let mut done = Done::default();
    let mut current = Context { default_model: node.loop_model.clone().or(context.default_model.clone()), ..context.clone() };
    // How the loop ends if it is not by itself.
    let mut failed_at: Option<(NodeStatus, String)> = None;
    let mut started = 0;
    let mut running = JoinSet::new();
    // Turns that are over, until those before them are too.
    let mut ended: BTreeMap<usize, Done> = BTreeMap::new();
    let mut next_kept = 0;
    let outcome = loop {
        while running.len() < at_once as usize && failed_at.is_none() && !step.is_cancelled() {
            let i = started;
            let item = match &turns {
                Turns::Items(items) if i < count => items[i].clone(),
                Turns::Items(_) => break,
                Turns::While(rules) => {
                    match rules.decide(|text| resolve(text, &step.scope, &current), |line| step.log(line)) {
                        Ok(true) if i < count => (i + 1).to_string(),
                        // Going on would act on something that is not settled
                        Ok(true) => {
                            failed_at = Some((NodeStatus::Failed, format!("The condition is still true after {} turns (limit of this loop)", count)));
                            break;
                        }
                        Ok(false) => break,
                        Err(e) => {
                            failed_at = Some((NodeStatus::Failed, e));
                            break;
                        }
                    }
                }
            };
            step.log(match &turns {
                Turns::Items(_) => format!("--- Loop iteration {}/{}: {} ---", i + 1, count, item),
                Turns::While(_) => format!("--- Turn {} (at most {}) ---", i + 1, count),
            });
            current.variables.insert("LOOP_ITEM".into(), item);
            current.variables.insert("LOOP_INDEX".into(), i.to_string());
            current.variables.insert("LOOP_COUNT".into(), count.to_string());
            current.key_prefix = format!("{}{}[{}]/", context.key_prefix, node.id, i);
            current.iteration = Some((node.id.clone(), i as u32));
            current.deadline = [context.deadline, loop_deadline, after(node.timeout)].into_iter().flatten().min();
            if at_once > 1 {
                current.lane = format!("{}[{}] ", context.lane, i + 1);
            }
            let (run, scope, children, turn) = (step.run.clone(), step.scope.clone(), children.clone(), current.clone());
            running.spawn(async move { (i, run_graph(&run, &scope, &children, turn, true).await) });
            started += 1;
        }

        let Some(turn) = running.join_next().await else {
            break match failed_at {
                Some((status, why)) => Outcome::new(status, why),
                None if matches!(turns, Turns::While(_)) => Outcome::new(NodeStatus::Success, format!("Loop completed: {} turns", started)),
                None => Outcome::new(NodeStatus::Success, format!("Loop completed: {} items", count)),
            };
        };
        match turn {
            Ok((i, turn)) => {
                if let Some(problem) = turn.problem().filter(|_| failed_at.is_none()) {
                    let of = if matches!(turns, Turns::Items(_)) { format!("item {}/{}", i + 1, count) } else { format!("turn {}", i + 1) };
                    let why = if problem == NodeStatus::Failed { "Loop stopped by a failure at" } else { "Stopped at" };
                    failed_at = Some((problem, format!("{} {}", why, of)));
                }
                ended.insert(i, turn);
            }
            Err(e) => {
                log::error!("A turn of the loop {} crashed: {}", node.id, e);
                failed_at = Some((NodeStatus::Failed, "Internal error in AgentFlow: this loop was stopped. See the error log.".into()));
            }
        }
        while let Some(turn) = ended.remove(&next_kept) {
            next_kept += 1;
            keep(&mut done, turn, &mut current, at_once == 1);
        }
    };
    step.keep(done);
    outcome
}

/// Add what a turn gave to what the ones before it did.
fn keep(done: &mut Done, turn: Done, current: &mut Context, next_sees_it: bool) {
    done.cost += turn.cost;
    done.fresh |= turn.fresh;
    // Steps that did not run in this turn erase what they gave before, but not the list of it
    let is_list = |name: &str| turn.results.keys().any(|id| name.strip_suffix("_all") == Some(id));
    done.outputs.extend(turn.outputs.iter().filter(|(name, _)| !is_list(name)).map(|(k, v)| (k.clone(), v.clone())));
    for (id, result) in &turn.results {
        let name = format!("{}_all", id);
        // A loop inside this one already made a list
        let list = turn.outputs.get(&name).filter(|list| !list.is_empty());
        let added = list.or(Some(&result.output).filter(|o| result.status == NodeStatus::Success && !o.is_empty()));
        let gathered = done.outputs.entry(name).or_default();
        if let Some(added) = added {
            if !gathered.is_empty() {
                gathered.push('\n');
            }
            gathered.push_str(added);
        }
    }
    if next_sees_it {
        current.reuse &= !turn.fresh;
        current.outputs.extend(done.outputs.clone());
    }
    for (id, result) in turn.results {
        if done.results.get(&id).is_none_or(|r| !r.status.is_problem()) {
            done.results.insert(id, result);
        }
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
        description: "Run children for each item, or while a condition is true",
        friendly_description: "Repeat steps for each item in a list",
        icon: "repeat",
        advanced: true,
        role: Role::Group,
        has_children: true,
        repeats: true,
        fields: vec![
            Field::new("config.mode", "Repeat", Input::Choice { options: vec![choice("", "For each item of a list"), choice("while", "As long as a condition is true")] }),
            Field { required: true, only: Some(LIST), placeholder: "{output.previous-step}, or one item per line", ..Field::new("instructions", "Items to repeat for", Input::Text) },
            Field {
                required: true,
                only: Some(("config.mode", &["while"])),
                help: "Checked before each turn. A step that has not run yet has an empty result.",
                ..Field::new("config.while", "Repeat as long as", Input::Rules { tests: TESTS })
            },
            Field { help: "They run once per item. The current one, or the number of the turn, is $LOOP_ITEM.", ..Field::new("children", "Steps to repeat", Input::Steps) },
            Field { advanced: true, only: Some(LIST), ..Field::new("loop_separator", "Items are separated by", Input::Separator) },
            Field { advanced: true, help: "If empty: 100 items, or 10 turns. Items after that are ignored; a condition still true after that is a failure.", ..Field::new("max_iterations", "At most", Input::Number { min: 1.0, max: MAX_ITEMS as f64 }) },
            Field { advanced: true, only: Some(LIST), placeholder: "1", help: "Items handled at the same time. More than 1: an item does not see the results of the others.", ..Field::new("config.at_once", "At once", Input::Number { min: 1.0, max: MAX_AT_ONCE as f64 }) },
            Field { advanced: true, placeholder: "No limit", ..Field::new("loop_timeout", "Time limit for the whole loop (seconds)", Input::Number { min: 1.0, max: 86_400.0 }) },
            Field { advanced: true, ..Field::new("loop_model", "Model for the AI steps inside", Input::Model) },
        ],
        how_to_use: "Repeats the nodes listed in \"children\" for each line of \"instructions\". The current item is $LOOP_ITEM. \"config\": {\"at_once\": 3} handles several items at the same time. To repeat until something is right instead: \"config\": {\"mode\": \"while\", \"while\": {\"any\": false, \"rules\": [{\"value\": \"{output.node-2}\", \"test\": \"is_not\", \"with\": \"OK\"}]}}, with the same tests as a condition, and \"max_iterations\" as a limit.",
        ..Manifest::new("loop")
    })
}
