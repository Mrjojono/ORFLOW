//! What is done with git every day, without writing a command. Any other command can be
//! written by hand.

use super::{choice, Boxed, Field, Input, Manifest, NodeKind};
use crate::engine::NodeStatus;
use crate::pipelines::PipelineNode;
use crate::policy::Action;
use crate::process::{self, Outcome};
use crate::projects;
use crate::step::Step;
use crate::text;
use serde_json::Value;
use std::collections::BTreeMap;
use tokio::process::Command;

/// What is shown of a change before it is done.
const MAX_SHOWN: usize = 6000;

pub struct Git(Manifest);

impl NodeKind for Git {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn check(&self, node: &PipelineNode, _: &str) -> Result<(), String> {
        let missing = |key: &str| node.config.get(key).and_then(Value::as_str).is_none_or(|t| t.trim().is_empty());
        match node.config.get("operation").and_then(Value::as_str).unwrap_or_default() {
            "" if node.instructions.trim().is_empty() => Err("it has no command".into()),
            "commit" if missing("message") => Err("it has no message for the commit".into()),
            "branch" | "switch" if missing("branch") => Err("it has no name of branch".into()),
            "" | "status" | "diff" | "log" | "commit" | "branch" | "switch" | "pull" | "push" => Ok(()),
            other => Err(format!("this version of AgentFlow does not know the git operation '{}'", other)),
        }
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            let operation = step.setting("operation").unwrap_or_default();
            let mut outcome = if operation.is_empty() {
                match step.script().await {
                    Ok(command) => step.execute(command, None, false).await,
                    Err(refused) => refused,
                }
            } else {
                match operate(step, &operation).await {
                    Ok(outcome) | Err(outcome) => outcome,
                }
            };
            if outcome.status == NodeStatus::Success {
                outcome.results = place(step).await;
            }
            outcome
        })
    }
}

/// Where the project is, once the step is over.
async fn place(step: &Step) -> BTreeMap<String, String> {
    let mut results = BTreeMap::new();
    for (name, args) in [("branch", ["branch", "--show-current"]), ("commit", ["rev-parse", "HEAD"])] {
        results.insert(name.to_string(), look(step, &args).await.unwrap_or_default());
    }
    results
}

fn git(args: &[&str]) -> Command {
    let mut command = Command::new("git");
    // Nobody is there to type a password: fail instead of waiting for ever.
    command.args(args).env("GIT_TERMINAL_PROMPT", "0").env("GIT_PAGER", "cat").env("GIT_EDITOR", "true");
    // Paths are only paths: git has a language of its own for them, which a result must not use.
    command.env("GIT_LITERAL_PATHSPECS", "1");
    command
}

/// Read something without showing it. None: git did not like it.
async fn look(step: &Step, args: &[&str]) -> Option<String> {
    let mut command = git(args);
    command.current_dir(step.project_path()).env("GIT_OPTIONAL_LOCKS", "0");
    let done = process::run(command, None, false, step.limit(), &step.run.cancel, |_| {}).await;
    (done.status == NodeStatus::Success).then(|| done.output.trim_end().to_string())
}

/// As the user would type it, for the rules and for the log.
fn spelled(args: &[&str]) -> String {
    let word = |arg: &&str| {
        let plain = !arg.is_empty() && arg.chars().all(|c| c.is_alphanumeric() || "-_./=@:+,".contains(c));
        if plain { arg.to_string() } else { format!("'{}'", arg.replace('\'', "'\\''")) }
    };
    format!("git {}", args.iter().map(word).collect::<Vec<_>>().join(" "))
}

/// The name of a branch that may come from a previous step: never an option.
async fn branch(step: &Step, key: &str) -> Result<Option<String>, Outcome> {
    let given = step.node.config.get(key).and_then(Value::as_str).unwrap_or_default();
    let name = step.resolve(given).map_err(|e| step.refuse(e))?.trim().to_string();
    if name.is_empty() {
        return Ok(None);
    }
    if name.starts_with('-') || look(step, &["check-ref-format", "--branch", &name]).await.is_none() {
        return Err(step.refuse(format!("'{}' cannot be the name of a branch", name)));
    }
    Ok(Some(name))
}

async fn operate(step: &Step, operation: &str) -> Result<Outcome, Outcome> {
    if look(step, &["rev-parse", "--is-inside-work-tree"]).await.is_none() && !step.is_cancelled() {
        return Err(step.refuse("This project is not a git repository"));
    }
    let needed = |name: Option<String>| name.ok_or_else(|| step.refuse("The name of the branch is empty"));
    match operation {
        "status" => run(step, &["status", "--short", "--branch"]).await,
        "diff" => match has_commits(step).await {
            true => run(step, &["diff", "HEAD"]).await,
            false => run(step, &["diff"]).await,
        },
        "log" => {
            let count = step.setting("count").and_then(|n| n.parse::<u32>().ok()).unwrap_or(10).max(1);
            run(step, &["log", "--oneline", "--no-decorate", &format!("--max-count={}", count)]).await
        }
        "commit" => commit(step).await,
        "branch" => {
            let name = needed(branch(step, "branch").await?)?;
            let from = branch(step, "from").await?;
            let mut args = vec!["switch", "--create", &name];
            args.extend(from.as_deref());
            confirm(step, &[&args], None).await?;
            run(step, &args).await
        }
        "switch" => {
            let name = needed(branch(step, "branch").await?)?;
            confirm(step, &[&["switch", &name]], None).await?;
            run(step, &["switch", &name]).await
        }
        "pull" => {
            confirm(step, &[&["pull", "--ff-only"]], None).await?;
            run(step, &["pull", "--ff-only"]).await
        }
        "push" => {
            let args = ["push", "--set-upstream", "origin", "HEAD"];
            let sent = look(step, &["log", "--oneline", "--no-decorate", "--max-count=50", "HEAD", "--not", "--remotes=origin"]).await;
            let sent = sent.map(|commits| if commits.is_empty() { "No new commit".to_string() } else { format!("Commits to send:\n{}", commits) });
            confirm(step, &[&args], sent).await?;
            run(step, &args).await
        }
        other => Err(step.refuse(format!("This version of AgentFlow does not know the git operation '{}'", other))),
    }
}

async fn has_commits(step: &Step) -> bool {
    look(step, &["rev-parse", "--verify", "--quiet", "HEAD"]).await.is_some()
}

async fn commit(step: &Step) -> Result<Outcome, Outcome> {
    let text = |key: &str| {
        let given = step.node.config.get(key).and_then(Value::as_str).unwrap_or_default();
        step.resolve(given).map_err(|e| step.refuse(e))
    };
    let message = text("message")?;
    if message.trim().is_empty() {
        return Err(step.refuse("The message of the commit is empty"));
    }
    let chosen = text("files")?;
    let files: Vec<&str> = chosen.lines().flat_map(|l| l.split(',')).map(str::trim).filter(|f| !f.is_empty()).collect();
    let with_files = |args: &[&str]| -> Vec<String> {
        let paths = if files.is_empty() { &["."][..] } else { &files };
        let all = args.iter().chain(&["--"]).chain(paths);
        all.map(|a| a.to_string()).collect()
    };
    let top = look(step, &["rev-parse", "--show-toplevel"]).await.unwrap_or_default();
    let status = with_files(&["status", "--short", "--untracked-files=all"]);
    let changes = look(step, &refs(&status)).await.ok_or_else(|| step.refuse("The changes cannot be read"))?;
    if changes.is_empty() {
        step.log(format!("Nothing to commit in {}", top));
        return Ok(Outcome::new(NodeStatus::Success, "Nothing to commit"));
    }
    let add = with_files(&["add", "--all"]);
    let message = format!("--message={}", message.trim());
    // The end of a merge is committed as a whole.
    let merging = look(step, &["rev-parse", "--verify", "--quiet", "MERGE_HEAD"]).await.is_some();
    let record = if merging { vec!["commit".into(), message] } else { with_files(&["commit", &message, "--only"]) };
    confirm(step, &[&refs(&add), &refs(&record)], Some(format!("Files:\n{}", changes))).await?;
    let added = run(step, &refs(&add)).await?;
    if added.status != NodeStatus::Success {
        return Ok(added);
    }
    run(step, &refs(&record)).await
}

fn refs(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

/// The rules of the project first, then the user, unless this step says it does not need to ask.
/// A file that says nothing about it asks: it may have been written by hand or by a model.
async fn confirm(step: &Step, commands: &[&[&str]], shown: Option<String>) -> Result<(), Outcome> {
    let policy = projects::policy(step.project_path()).map_err(|e| step.refuse(e))?;
    let written = commands.iter().map(|args| spelled(args)).collect::<Vec<_>>().join("\n");
    let (mut action, mut why) = policy.check(&written);
    let unattended = step.node.config.get("unattended").and_then(Value::as_bool).unwrap_or_default();
    if action == Action::Allow && !unattended {
        (action, why) = (Action::Ask, "changes the repository".into());
    }
    let what = match shown {
        Some(shown) => format!("{}\n\n{}", written, text::head(&shown, MAX_SHOWN)),
        None => written,
    };
    step.permit(action, why, &what).await
}

async fn run(step: &Step, args: &[&str]) -> Result<Outcome, Outcome> {
    step.log(format!("$ {}", spelled(args)));
    Ok(step.execute(git(args), None, false).await)
}

pub fn git_step() -> Git {
    const CHANGES: &[&str] = &["commit", "branch", "switch", "pull", "push"];
    const OPERATION: &str = "config.operation";
    Git(Manifest {
        label: "Git",
        friendly_label: "Git Action",
        description: "Run a git operation",
        friendly_description: "Save or read the changes of your project",
        icon: "git",
        commands: true,
        retries: true,
        results: &["branch", "commit"],
        fields: vec![
            Field { plain: true, initial: "status".into(), ..Field::new(OPERATION, "What to do", Input::Choice {
                options: vec![
                    choice("", "Another command"),
                    choice("status", "Show what changed"),
                    choice("diff", "Show the changes in detail"),
                    choice("log", "List the last commits"),
                    choice("commit", "Commit the changes"),
                    choice("branch", "Create a branch"),
                    choice("switch", "Go to a branch"),
                    choice("pull", "Pull"),
                    choice("push", "Push the branch"),
                ],
            }) },
            Field { required: true, only: Some((OPERATION, &[""])), placeholder: "e.g., git fetch --all", ..Field::new("instructions", "Git command", Input::Code) },
            Field { required: true, only: Some((OPERATION, &["commit"])), placeholder: "e.g., Fix {output.previous-step}", ..Field::new("config.message", "Message", Input::Code) },
            Field { only: Some((OPERATION, &["commit"])), placeholder: "src/app.ts, README.md", help: "Separated by commas. None: everything that changed.", ..Field::new("config.files", "Files", Input::Line) },
            Field { required: true, only: Some((OPERATION, &["branch", "switch"])), placeholder: "feature/login", ..Field::new("config.branch", "Name of the branch", Input::Line) },
            Field { only: Some((OPERATION, &["branch"])), placeholder: "The current one", ..Field::new("config.from", "Starting from", Input::Line) },
            Field { only: Some((OPERATION, &["log"])), placeholder: "10", ..Field::new("config.count", "How many", Input::Number { min: 1.0, max: 200.0 }) },
            Field { only: Some((OPERATION, CHANGES)), help: "Otherwise this step shows what will change and waits for your answer. The rules of the project can ask anyway.", ..Field::new("config.unattended", "Go on without asking me", Input::Switch) },
        ],
        how_to_use: "Work with git. \"config\": {\"operation\": \"commit\", \"message\": \"…\"} commits everything (\"files\": \"a.ts, b.ts\" for some of them). Other operations: status, diff, log, branch and switch (with \"branch\": \"name\"), pull, push. Those that change something ask the user first. For anything else, no operation and the command in \"instructions\". Then {output.<this node>.branch} and {output.<this node>.commit} say where the project is.",
        ..Manifest::new("git")
    })
}
