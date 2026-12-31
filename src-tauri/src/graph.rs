//! What runs after what. Pure functions, no execution here.
//!
//! A pipeline is planned one group at a time: the children of a `parallel` or `loop`
//! belong to their group, which runs them itself. A link that touches a child from
//! outside is therefore seen, at the outer level, as a link with its group.

use crate::executor::NodeStatus;
use crate::pipeline_engine::Pipeline;
use std::collections::{HashMap, HashSet};

/// A link between two steps of the same plan.
#[derive(Debug, Clone)]
pub struct Link {
    /// The step whose result decides. It may be inside `source`.
    pub from: String,
    pub source: String,
    pub target: String,
    pub condition: Option<String>,
    /// Closes a cycle: it triggers a retry instead of ordering steps.
    pub back: bool,
}

#[derive(Debug, Default)]
pub struct Plan {
    /// Steps that can start together, level after level.
    pub levels: Vec<Vec<String>>,
    pub links: Vec<Link>,
}

/// Does this link let its target run? Without a condition, only success does.
pub fn should_execute_edge(condition: &Option<String>, status: &NodeStatus) -> bool {
    match condition.as_deref() {
        Some("always") => true,
        Some("failure") => *status == NodeStatus::Failed,
        _ => *status == NodeStatus::Success,
    }
}

/// The group each child belongs to. A step runs in one group only: the first that lists it.
pub fn group_parents(pipeline: &Pipeline) -> Result<HashMap<String, String>, String> {
    let ids: HashSet<&str> = pipeline.nodes.iter().map(|n| n.id.as_str()).collect();
    let mut parents: HashMap<String, String> = HashMap::new();
    for group in pipeline.nodes.iter().filter(|n| matches!(n.node_type.as_str(), "parallel" | "loop")) {
        for child in group.children.iter().flatten() {
            if *child != group.id && ids.contains(child.as_str()) {
                parents.entry(child.clone()).or_insert_with(|| group.id.clone());
            }
        }
    }
    for start in parents.keys() {
        let mut at = start;
        for _ in 0..=parents.len() {
            match parents.get(at) {
                Some(parent) => at = parent,
                None => break,
            }
        }
        if parents.contains_key(at) {
            return Err(format!("Groups contain each other around step '{}'", at));
        }
    }
    Ok(parents)
}

/// Plan the steps in `members`, in that order when nothing else decides.
pub fn plan(pipeline: &Pipeline, members: &[String], parents: &HashMap<String, String>) -> Plan {
    let known: HashSet<&str> = members.iter().map(String::as_str).collect();
    let owner = |id: &str| -> Option<String> {
        let mut at = id;
        while !known.contains(at) {
            at = parents.get(at)?;
        }
        Some(at.to_string())
    };

    let mut links: Vec<Link> = pipeline
        .edges
        .iter()
        .filter_map(|e| {
            let (source, target) = (owner(&e.from)?, owner(&e.to)?);
            // Between a group and its own children, the group decides.
            (source != target || (e.from == source && e.to == source)).then(|| Link {
                from: e.from.clone(),
                source,
                target,
                condition: e.condition.clone(),
                back: false,
            })
        })
        .collect();

    let nodes: Vec<&str> = members.iter().map(String::as_str).collect();
    let cycles = closing_edges(&nodes, &links);
    links.retain_mut(|link| {
        link.back = cycles.contains(&(link.source.clone(), link.target.clone()));
        // A group followed by a step that feeds one of its children is a cycle nobody drew.
        // It only makes sense as a retry.
        !link.back
            || link.condition.as_deref() == Some("failure")
            || pipeline.edges.iter().any(|e| e.from == link.source && e.to == link.target)
    });

    let mut waits: HashMap<&str, usize> = nodes.iter().map(|n| (*n, 0)).collect();
    for link in links.iter().filter(|l| !l.back) {
        *waits.entry(link.target.as_str()).or_default() += 1;
    }
    let mut after: HashMap<&str, Vec<&str>> = HashMap::new();
    for link in links.iter().filter(|l| !l.back) {
        after.entry(link.source.as_str()).or_default().push(link.target.as_str());
    }
    let mut levels = Vec::new();
    let mut level: Vec<&str> = nodes.iter().copied().filter(|n| waits[n] == 0).collect();
    while !level.is_empty() {
        let mut next = Vec::new();
        for target in level.iter().flat_map(|n| after.get(n).into_iter().flatten()) {
            if let Some(count) = waits.get_mut(target) {
                *count -= 1;
                if *count == 0 {
                    next.push(*target);
                }
            }
        }
        levels.push(level.iter().map(|n| n.to_string()).collect());
        level = next;
    }
    Plan { levels, links }
}

/// Links that point back to a step still being explored: removing them leaves no cycle.
fn closing_edges(nodes: &[&str], links: &[Link]) -> HashSet<(String, String)> {
    let mut after: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut has_source: HashSet<&str> = HashSet::new();
    for link in links {
        after.entry(link.source.as_str()).or_default().push(link.target.as_str());
        has_source.insert(link.target.as_str());
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        Open,
        Done,
    }
    let mut marks: HashMap<&str, Mark> = HashMap::new();
    let mut closing = HashSet::new();
    // Entry points first, so that the link found is the one that goes back up.
    let starts = nodes.iter().filter(|n| !has_source.contains(**n)).chain(nodes.iter());
    for start in starts {
        if marks.contains_key(start) {
            continue;
        }
        marks.insert(start, Mark::Open);
        let mut path: Vec<(&str, usize)> = vec![(start, 0)];
        while let Some((node, i)) = path.last_mut() {
            let node = *node;
            let Some(next) = after.get(node).and_then(|targets| targets.get(*i)).copied() else {
                marks.insert(node, Mark::Done);
                path.pop();
                continue;
            };
            *i += 1;
            match marks.get(next) {
                Some(Mark::Open) => {
                    closing.insert((node.to_string(), next.to_string()));
                }
                Some(Mark::Done) => {}
                None => {
                    marks.insert(next, Mark::Open);
                    path.push((next, 0));
                }
            }
        }
    }
    closing
}

impl Plan {
    /// `starts` and every step after them.
    pub fn reachable<'a>(&self, starts: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
        let mut seen: HashSet<String> = HashSet::new();
        let mut queue: Vec<String> = starts.into_iter().map(str::to_string).collect();
        while let Some(id) = queue.pop() {
            if seen.contains(&id) {
                continue;
            }
            queue.extend(self.links.iter().filter(|l| !l.back && l.source == id).map(|l| l.target.clone()));
            seen.insert(id);
        }
        seen
    }

    /// The user drew another way to `target` for when `failed` fails.
    pub fn is_rescued(&self, failed: &str, target: &str) -> bool {
        let branches = self
            .links
            .iter()
            .filter(|l| !l.back && l.from == failed && l.condition.as_deref() == Some("failure"))
            .map(|l| l.target.as_str());
        self.reachable(branches).contains(target)
    }
}

/// Links of the whole pipeline that close a cycle.
pub fn find_back_edges(pipeline: &Pipeline) -> HashSet<(String, String)> {
    build_execution_order(pipeline).1
}

/// Execution levels of the whole pipeline, groups counting as one step.
pub fn build_execution_order(pipeline: &Pipeline) -> (Vec<Vec<String>>, HashSet<(String, String)>) {
    let Ok(parents) = group_parents(pipeline) else {
        return Default::default();
    };
    let members = top_level(pipeline, &parents);
    let plan = plan(pipeline, &members, &parents);
    let back = plan.links.into_iter().filter(|l| l.back).map(|l| (l.source, l.target)).collect();
    (plan.levels, back)
}

pub fn top_level(pipeline: &Pipeline, parents: &HashMap<String, String>) -> Vec<String> {
    pipeline.nodes.iter().map(|n| &n.id).filter(|id| !parents.contains_key(*id)).cloned().collect()
}
