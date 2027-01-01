//! Gives a task to an agent that can work on the project. See `runtimes`.

use super::{choice, Boxed, Field, Input, Manifest, NodeKind};
use crate::brief::Share;
use crate::pipelines::{safe_name_of, PipelineNode};
use crate::process::Outcome;
use crate::projects;
use crate::runtimes::{self, Work};
use crate::secrets;
use crate::step::Step;
use tokio::process::Command;

pub struct AiTask(Manifest);

impl NodeKind for AiTask {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn check(&self, node: &PipelineNode, project_path: &str) -> Result<(), String> {
        if node.requires_tools.is_empty() {
            return Ok(());
        }
        let available = runtimes::usual().tools(project_path);
        let missing: Vec<&str> = node.requires_tools.iter().filter(|t| !available.contains(*t)).map(String::as_str).collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(format!("missing MCP tools [{}]", missing.join(", ")))
        }
    }

    fn task(&self, step: &Step) -> String {
        prompt(step).unwrap_or_else(|e| e)
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            match command(step).and_then(|command| Ok((command, prompt(step)?))) {
                Ok((command, prompt)) => {
                    if let Some(given) = step.brief(Share::All).ok().and_then(|(brief, share)| brief.summary(share)) {
                        step.log(given);
                    }
                    step.execute(command, Some(prompt), Some(runtimes::usual().reader())).await
                }
                Err(e) => step.refuse(e),
            }
        })
    }
}

/// Its task, then what it has to know of the project.
fn prompt(step: &Step) -> Result<String, String> {
    let (brief, share) = step.brief(Share::All)?;
    Ok(format!("{}{}", step.prompt(), brief.for_agent(share)))
}

fn command(step: &Step) -> Result<Command, String> {
    let (node, run) = (&step.node, &step.run);
    if let Some(agent) = &node.agent {
        let pipeline = &step.scope.pipeline.name;
        let own = safe_name_of(&run.project_path, pipeline);
        if *agent == own || *agent == format!("_pipeline--{}", own) {
            return Err(format!(
                "Self-reference detected: node '{}' references agent '{}' which belongs to the current pipeline '{}'. This would cause an infinite loop.",
                node.name, agent, pipeline
            ));
        }
    }
    let runtime = runtimes::usual();
    run.providers.check_on(runtime.id(), runtime.name())?;
    let model = step.model();
    let work = Work { agent: node.agent.as_deref(), model: model.as_deref(), session: step.session.as_ref().map(|s| s.id.as_str()) };
    let mut command = runtime.command(&run.cli_path, &work, &projects::policy(&run.project_path)?);
    for name in secrets::used_in(&node.instructions) {
        command.env(secrets::var_of(&name), run.secrets.get(&name)?);
    }
    Ok(command)
}

pub fn ai_task() -> AiTask {
    AiTask(Manifest {
        label: "AI Task",
        friendly_label: "AI Step",
        description: "Run a prompt with Claude Code",
        friendly_description: "Ask Claude to do something with your code",
        icon: "sparkles",
        ai: true,
        talks: true,
        retries: true,
        fields: vec![
            Field { required: true, placeholder: "e.g., Review the code for bugs and suggest improvements", ..Field::new("instructions", "What should this step do?", Input::Text) },
            Field { help: "A Claude agent of this project, or none to use the instructions only", ..Field::new("agent", "Agent", Input::Agent) },
            Field { help: "Haiku is the fastest, Opus the most capable", ..Field::new("model", "Model", Input::Model) },
            Field { advanced: true, help: "Names of MCP servers. The run does not start if one is missing.", placeholder: "e.g., mcp-atlassian, github-mcp", ..Field::new("requires_tools", "MCP tools required", Input::List) },
            Field { advanced: true, help: "Its instructions and the list of its documents, written in the page of the project", ..Field::new("config.project", "What it is told about the project", Input::Choice {
                options: vec![choice("", "Instructions and documents"), choice("instructions", "Instructions only"), choice("none", "Nothing")],
            }) },
            Field { help: "Skips this step when its instructions are the same as last time", ..Field::new("cache", "Reuse the result if nothing changed", Input::Switch) },
        ],
        how_to_use: "Ask Claude to perform a task. Put the prompt in \"instructions\".",
        ..Manifest::new("ai-task")
    })
}
