//! What runs after what. Pure functions, no execution here.
//!
//! A pipeline is planned one group at a time: the children of a `parallel` or `loop`
//! belong to their group, which runs them itself. A link that touches a child from
//! outside is therefore seen, at the outer level, as a link with its group.

use crate::engine::{to_env_var_name, NodeStatus};
use crate::how::{Extent, Part};
use crate::nodes::{self, Role};
use crate::pipelines::{Pipeline, PipelineNode};
use std::collections::{HashMap, HashSet};

/// A link between two steps of the same plan.
#[derive(Debug, Clone)]
pub struct Link {
    /// The step whose result decides. It may be inside `source`.
    pub from: String,
    pub source: String,
    pub target: String,
    pub condition: Option<String>,
    /// Way out of `from`, when there are several.
    pub output: Option<String>,
    /// Closes a cycle: it triggers a retry instead of ordering steps.
    pub back: bool,
}

#[derive(Debug, Default)]
pub struct Plan {
    /// Steps that can start together, level after level.
    pub levels: Vec<Vec<String>>,
    pub links: Vec<Link>,
    /// What must be over before each step is considered: the sources of its links, and the
    /// steps whose results it mentions.
    needs: HashMap<String, Vec<String>>,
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
    for group in pipeline.nodes.iter().filter(|n| nodes::find(&n.node_type).is_some_and(|k| k.manifest().has_children)) {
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
                output: e.output.clone(),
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

    let levels = levels(&nodes, links.iter().filter(|l| !l.back).map(|l| (l.source.as_str(), l.target.as_str())));
    let mut needs: HashMap<String, Vec<String>> = HashMap::new();
    for link in links.iter().filter(|l| !l.back) {
        needs.entry(link.target.clone()).or_default().push(link.source.clone());
    }
    Plan { levels, links, needs }
}

/// Steps grouped by the length of the longest way that leads to them.
fn levels<'a>(nodes: &[&'a str], before: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<Vec<String>> {
    let mut waits: HashMap<&str, usize> = nodes.iter().map(|n| (*n, 0)).collect();
    let mut after: HashMap<&str, Vec<&str>> = HashMap::new();
    for (source, target) in before {
        *waits.entry(target).or_default() += 1;
        after.entry(source).or_default().push(target);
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
    levels
}

pub fn slug(name: &str) -> String {
    name.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect()
}

/// Names under which the other steps find the results of this one.
pub fn names_given(node: &PipelineNode) -> Vec<String> {
    let mut names = vec![node.id.clone(), format!("{}_all", node.id), slug(&node.name)];
    names.extend(node.outputs.iter().cloned());
    names
}

/// Every name the text of this step uses for a result: `{output.name}` and `$NAME`.
pub fn names_used(node: &PipelineNode) -> HashSet<String> {
    let mut names: HashSet<String> = node.inputs.iter().cloned().collect();
    for text in node.texts() {
        for (name, _) in text.split("{output.").skip(1).filter_map(|rest| rest.split_once('}')) {
            names.insert(name.to_string());
            // `step.name`: one of the results of a called pipeline
            names.extend(name.split_once('.').map(|(step, _)| step.to_string()));
        }
        names.extend(text.split('$').skip(1).filter_map(|rest| {
            let rest = rest.strip_prefix('{').unwrap_or(rest);
            let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(rest.len());
            (end > 0).then(|| format!("${}", &rest[..end]))
        }));
    }
    names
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
    /// Make each step wait for the results that it, or a step inside it, mentions. Not when
    /// they come after it: it then sees them if it runs again.
    pub fn wait_for_mentions(&mut self, pipeline: &Pipeline, parents: &HashMap<String, String>) {
        let members: Vec<String> = self.levels.iter().flatten().cloned().collect();
        let known: HashSet<&str> = members.iter().map(String::as_str).collect();
        let owner = |id: &str| {
            let mut at = id;
            while !known.contains(at) {
                at = parents.get(at)?;
            }
            Some(at.to_string())
        };
        let inside: Vec<(&PipelineNode, String)> =
            pipeline.nodes.iter().filter(|n| !nodes::is(n, Role::Note)).filter_map(|n| Some((n, owner(&n.id)?))).collect();
        let mut givers: HashMap<String, Vec<&String>> = HashMap::new();
        for (node, source) in &inside {
            for name in names_given(node) {
                givers.entry(format!("${}", to_env_var_name(&name))).or_default().push(source);
                givers.entry(name).or_default().push(source);
            }
        }
        let mut changed = false;
        for (node, target) in &inside {
            let mut sources: Vec<&String> = names_used(node).iter().filter_map(|n| givers.get(n)).flatten().copied().collect();
            sources.sort_unstable();
            sources.dedup();
            for source in sources {
                if source != target && !self.before(target).contains(source) && !self.before(source).contains(target) {
                    self.needs.entry(target.clone()).or_default().push(source.clone());
                    changed = true;
                }
            }
        }
        if changed {
            let nodes: Vec<&str> = members.iter().map(String::as_str).collect();
            let pairs = members.iter().flat_map(|target| self.needs(target).iter().map(move |s| (s.as_str(), target.as_str())));
            self.levels = levels(&nodes, pairs);
        }
    }

    /// Steps that must be over before this one is considered.
    pub fn needs(&self, id: &str) -> &[String] {
        self.needs.get(id).map_or(&[], Vec::as_slice)
    }

    /// Every step that must be over before this one, near or far.
    fn before<'a>(&'a self, id: &str) -> HashSet<&'a String> {
        let mut seen = HashSet::new();
        let mut queue: Vec<&String> = self.needs(id).iter().collect();
        while let Some(id) = queue.pop() {
            if seen.insert(id) {
                queue.extend(self.needs(id));
            }
        }
        seen
    }

    /// Every step whose results this one may see: those that lead to it, links back included.
    /// The others may or may not be over: what they give would depend on chance.
    pub fn sees(&self, id: &str) -> HashSet<String> {
        let back: Vec<&Link> = self.links.iter().filter(|l| l.back).collect();
        let mut seen = HashSet::new();
        let mut queue = vec![id];
        while let Some(at) = queue.pop() {
            let returning = back.iter().filter(|l| l.target == at).map(|l| &l.source);
            for source in self.needs(at).iter().chain(returning) {
                if seen.insert(source.clone()) {
                    queue.push(source);
                }
            }
        }
        seen
    }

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

/// A part of a pipeline to run.
#[derive(Debug, Default)]
pub struct Selection {
    /// Every step concerned, in the order of the file.
    pub members: Vec<String>,
    /// Those that are not run: they give what they gave before.
    pub recorded: HashSet<String>,
}

pub fn select(pipeline: &Pipeline, parents: &HashMap<String, String>, part: &Part) -> Result<Selection, String> {
    let top = top_level(pipeline, parents);
    if !top.contains(&part.step) {
        return Err(match parents.get(&part.step) {
            Some(_) => "This step runs with its group: choose the group instead".into(),
            None => "This step no longer exists".to_string(),
        });
    }
    let mut plan = plan(pipeline, &top, parents);
    plan.wait_for_mentions(pipeline, parents);
    let before = |id: &String| plan.before(id).into_iter().cloned().collect::<HashSet<_>>();
    let mut inside = HashSet::from([part.step.clone()]);
    match part.extent {
        Extent::Until => inside.extend(before(&part.step)),
        Extent::From => inside.extend(top.iter().filter(|id| plan.before(id).contains(&part.step)).cloned()),
        Extent::Only => {}
    }
    let recorded: HashSet<String> = inside.iter().flat_map(before).filter(|id| !inside.contains(id)).collect();
    Ok(Selection { members: top.into_iter().filter(|id| inside.contains(id) || recorded.contains(id)).collect(), recorded })
}

pub fn top_level(pipeline: &Pipeline, parents: &HashMap<String, String>) -> Vec<String> {
    pipeline.nodes.iter().map(|n| &n.id).filter(|id| !parents.contains_key(*id)).cloned().collect()
}
