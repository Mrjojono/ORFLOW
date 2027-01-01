//! What a pipeline file means changes with time. Each change has a number, and a way to bring
//! older files up to date.
//!
//! To change the meaning of what is in the files, or what they can hold: add a `Change` at the
//! end of `CHANGES`, never edit the ones before it. `LATEST` follows.

use crate::nodes;
use crate::pipelines::Pipeline;
use crate::shell::{self, Place, Reference};
use serde::Serialize;

struct Change {
    /// What only the user can decide. `None`: this pipeline is not concerned, or not in doubt.
    question: fn(&Pipeline) -> Option<Question>,
    /// Follow the answer. False: the user decides later, the file keeps its number.
    apply: fn(&mut Pipeline, answer: &str) -> bool,
}

const CHANGES: &[Change] = &[
    // 1: a link without a condition means "on success". It used to mean "always".
    Change { question: about_links, apply: convert_links },
    // 2: scripts read their data from the environment. It used to be pasted in their text.
    Change { question: about_scripts, apply: convert_scripts },
    // 3: a step calls another pipeline by its identity. A name still works, and becomes an
    // identity when the pipeline is saved, see `pipelines::save_pipeline`.
    Change { question: |_| None, apply: |_, _| true },
    // 4: links that start from one way out of a step, loops that follow a condition, pipelines
    // that give something back. An older version would lose or ignore them.
    Change { question: |_| None, apply: |_, _| true },
    // 5: git steps that hold an operation instead of a command. An older version would run nothing.
    Change { question: |_| None, apply: |_, _| true },
    // 6: a step that says when the pipeline starts, and test data. An older version would lose it.
    Change { question: |_| None, apply: |_, _| true },
    // 7: a model of another service, as `service/model`. An older version would ask Claude for it.
    Change { question: |_| None, apply: |_, _| true },
];

/// The format of the files this version writes.
pub const LATEST: u32 = CHANGES.len() as u32;

#[derive(Debug, Serialize)]
pub struct Question {
    title: &'static str,
    message: String,
    buttons: Vec<Button>,
}

#[derive(Debug, Serialize)]
struct Button {
    value: &'static str,
    label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    style: Option<&'static str>,
}

fn button(value: &'static str, label: &'static str) -> Button {
    Button { value, label, style: None }
}
fn primary(value: &'static str, label: &'static str) -> Button {
    Button { value, label, style: Some("primary") }
}

#[derive(Debug, Serialize)]
pub struct Upgrade {
    pub pipeline: Pipeline,
    /// To ask before going further. Call `upgrade` again with the answer.
    pub question: Option<Question>,
    /// Why this version cannot use it.
    pub problem: Option<String>,
}

/// Bring a pipeline up to date, as far as possible without asking. `answer` is for the
/// question returned by the previous call.
pub fn upgrade(mut pipeline: Pipeline, mut answer: Option<&str>) -> Upgrade {
    while let Some(change) = CHANGES.get(pipeline.format as usize) {
        if let Some(question) = (change.question)(&pipeline) {
            match answer.take() {
                None => return Upgrade { pipeline, question: Some(question), problem: None },
                Some(answer) if !(change.apply)(&mut pipeline, answer) => break,
                Some(_) => {}
            }
        }
        pipeline.format += 1;
    }
    let problem = check(&pipeline).err();
    Upgrade { pipeline, question: None, problem }
}

/// A file from a newer version may hold things this one would lose or misunderstand.
pub fn check(pipeline: &Pipeline) -> Result<(), String> {
    if pipeline.format > LATEST {
        Err(format!("\"{}\" was made with a newer version of AgentFlow. Update the app to change it or run it.", pipeline.name))
    } else {
        Ok(())
    }
}

// --- 1: links ---

fn about_links(pipeline: &Pipeline) -> Option<Question> {
    let count = pipeline.edges.iter().filter(|e| e.condition.is_none()).count();
    let links = match count {
        0 => return None,
        1 => "One link has".to_string(),
        n => format!("{} links have", n),
    };
    Some(Question {
        title: "Links without a condition",
        message: format!(
            "\"{}\" was made with an older version. {} no condition: the next step used to run even after a failure. \
             It now runs only after a success.",
            pipeline.name, links
        ),
        buttons: vec![primary("success", "Only after a success"), button("always", "Run even after a failure")],
    })
}

fn convert_links(pipeline: &mut Pipeline, answer: &str) -> bool {
    if answer == "always" {
        for link in pipeline.edges.iter_mut().filter(|e| e.condition.is_none()) {
            link.condition = Some("always".into());
        }
    }
    matches!(answer, "success" | "always")
}

// --- 2: scripts ---

#[derive(Default)]
struct Scripts {
    /// Steps to rewrite: their place in the pipeline and their new text.
    converted: Vec<(usize, String)>,
    /// Steps whose meaning may have changed, without a sure way to rewrite them.
    to_check: Vec<usize>,
}

/// Names between `start` and `}`: every `x` of `{output.x}`.
fn names_after<'a>(text: &'a str, start: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    text.match_indices(start).filter_map(move |(i, _)| text[i + start.len()..].split_once('}').map(|(name, _)| name))
}

fn old_scripts(pipeline: &Pipeline) -> Scripts {
    let mut found = Scripts::default();
    let mut variables: Vec<Reference> = Vec::new();
    for (key, value) in &pipeline.variables {
        for text in [format!("${}", key), format!("${{{}}}", key)] {
            variables.push(Reference { text, var: key.clone(), value: value.clone(), is_data: false });
        }
    }
    for (i, node) in pipeline.nodes.iter().enumerate() {
        if !nodes::find(&node.node_type).is_some_and(|k| k.manifest().commands) {
            continue;
        }
        let mut references = variables.clone();
        for start in ["{output.", "{input."] {
            references.extend(names_after(&node.instructions, start).map(|name| Reference {
                text: format!("{}{}}}", start, name),
                var: "data".into(),
                value: String::new(),
                is_data: true,
            }));
        }
        let converted = shell::convert(&node.instructions, &references);
        let script = converted.as_deref().unwrap_or(&node.instructions);
        let doubtful = match shell::prepare(script, &references) {
            Ok((_, used)) => used.iter().any(|f| f.place != Place::Quoted && shell::has_syntax(&f.reference.value)),
            Err(_) => true,
        };
        if doubtful {
            found.to_check.push(i);
        }
        found.converted.extend(converted.map(|script| (i, script)));
    }
    found
}

fn about_scripts(pipeline: &Pipeline) -> Option<Question> {
    let found = old_scripts(pipeline);
    if found.converted.is_empty() && found.to_check.is_empty() {
        return None;
    }
    let names = |steps: Vec<usize>| {
        steps.iter().map(|i| format!("\"{}\"", pipeline.nodes[*i].name)).collect::<Vec<_>>().join(", ")
    };
    let mut message = format!(
        "\"{}\" was made with an older version, which pasted variables and results into the text of commands. \
         They are now given separately, so that their content cannot run by accident.",
        pipeline.name
    );
    let buttons = if found.converted.is_empty() {
        vec![primary("convert", "I will check them")]
    } else {
        let steps = names(found.converted.iter().map(|(i, _)| *i).collect());
        message += &format!(" These steps run one as a command, and need \"eval\" to keep doing it: {}.", steps);
        vec![button("later", "Not now"), primary("convert", "Update these steps")]
    };
    if !found.to_check.is_empty() {
        message += &format!(" Check these steps yourself, their variables hold quotes or symbols: {}.", names(found.to_check));
    }
    Some(Question { title: "Commands made from variables", message, buttons })
}

fn convert_scripts(pipeline: &mut Pipeline, answer: &str) -> bool {
    if answer != "convert" {
        return false;
    }
    for (i, script) in old_scripts(pipeline).converted {
        pipeline.nodes[i].instructions = script;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn old(format: u32, nodes: Value, edges: Value) -> Pipeline {
        serde_json::from_value(json!({ "name": "old", "format": format, "variables": { "cmd": "a && b" }, "nodes": nodes, "edges": edges })).unwrap()
    }
    fn step(id: &str, kind: &str, instructions: &str) -> Value {
        json!({ "id": id, "name": id, "type": kind, "instructions": instructions, "position": { "x": 0, "y": 0 } })
    }
    fn conditions(p: &Pipeline) -> Vec<Option<&str>> {
        p.edges.iter().map(|e| e.condition.as_deref()).collect()
    }
    fn everything() -> Pipeline {
        old(
            0,
            json!([
                step("build", "shell", "$cmd"),
                step("say", "git", "git commit -m \"$cmd\""),
                step("opts", "shell", "npm test $cmd"),
                step("run", "shell", "{output.build}"),
                step("ai", "ai-task", "$cmd")
            ]),
            json!([{ "id": "e", "from": "build", "to": "say" }, { "id": "f", "from": "build", "to": "run", "condition": "failure" }]),
        )
    }

    #[test]
    fn each_change_asks_its_question_in_order() {
        let first = upgrade(everything(), None);
        assert_eq!((first.pipeline.format, first.question.unwrap().title), (0, "Links without a condition"));

        let second = upgrade(first.pipeline, Some("always"));
        assert_eq!(conditions(&second.pipeline), [Some("always"), Some("failure")]);
        let question = second.question.unwrap();
        assert_eq!((second.pipeline.format, question.title), (1, "Commands made from variables"));
        assert!(question.message.contains("to keep doing it: \"build\", \"run\".") && question.message.contains("symbols: \"opts\"."));

        let done = upgrade(second.pipeline, Some("convert"));
        assert!(done.question.is_none());
        assert_eq!(done.pipeline.format, LATEST);
        let texts: Vec<_> = done.pipeline.nodes.iter().map(|n| n.instructions.as_str()).collect();
        assert_eq!(texts, ["eval \"$cmd\"", "git commit -m \"$cmd\"", "npm test $cmd", "eval \"{output.build}\"", "$cmd"]);
    }

    #[test]
    fn deciding_later_changes_nothing() {
        for (format, answer) in [(0, "later"), (0, "?"), (1, "later")] {
            let mut before = everything();
            before.format = format;
            let after = upgrade(before.clone(), Some(answer));
            assert!(after.question.is_none());
            assert_eq!(json!(after.pipeline), json!(before));
        }
    }

    #[test]
    fn a_pipeline_that_is_not_concerned_is_brought_up_to_date_without_a_question() {
        let done = upgrade(old(0, json!([step("a", "shell", "ls")]), json!([])), None);
        assert!(done.question.is_none());
        assert_eq!(done.pipeline.format, LATEST);
    }

    #[test]
    fn a_newer_file_is_left_alone() {
        let newer = old(LATEST + 1, json!([]), json!([{ "id": "e", "from": "a", "to": "b" }]));
        assert!(check(&newer).unwrap_err().contains("newer version"));
        let after = upgrade(newer, Some("always"));
        assert!(after.problem.is_some());
        assert_eq!((after.pipeline.format, conditions(&after.pipeline)), (LATEST + 1, vec![None]));
    }
}
