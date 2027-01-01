//! What a kind of node can use to do its work: its texts, commands, questions, children.

use crate::brief::{Brief, Share};
use crate::db;
use crate::engine::{to_env_var_name, Answer, NodeStatus, Question};
use crate::graph;
use crate::how::How;
use crate::nodes;
use crate::pipelines::PipelineNode;
use crate::policy::Action;
use crate::process::{self, cancelled, Outcome, Reader, Said};
use crate::projects;
use crate::runner::{run_graph, Context, Done, Run, Scope, Session};
use crate::secrets;
use crate::shell::{self, Place, Reference};
use crate::text;
use crate::work::Progress;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::watch;

/// Share of each previous result given to an AI step.
const MAX_CONTEXT: usize = 4096;
/// Linux refuses a variable of the environment over 128 KB, and 2 MB for all of them.
const MAX_VALUE: usize = 120_000;
const MAX_ENVIRONMENT: usize = 1_000_000;
/// Command shown when asking for a confirmation.
const MAX_PREVIEW: usize = 20_000;
/// Would change how commands are found or started.
const RESERVED: &[&str] = &[
    "PATH", "HOME", "SHELL", "USER", "PWD", "IFS", "ENV", "BASH_ENV", "PS4", "LD_PRELOAD", "LD_LIBRARY_PATH", "NODE_OPTIONS",
];

/// A node about to run, or running.
pub struct Step {
    pub node: PipelineNode,
    pub(crate) run: Arc<Run>,
    pub(crate) scope: Arc<Scope>,
    pub(crate) context: Context,
    /// Conversation of an agent to continue.
    pub(crate) session: Option<Session>,
    /// True: stop here. The whole run is, or only this step.
    pub(crate) cancel: watch::Receiver<bool>,
    /// For a group: what was done inside it.
    pub(crate) inside: Mutex<Done>,
}

/// A question for the user.
#[derive(Default)]
pub struct Ask {
    pub limit: Option<Duration>,
    /// What the user has to look at.
    pub message: Option<String>,
    /// For a command: why it needs a confirmation, and what would run.
    pub reason: Option<String>,
    pub command: Option<String>,
    /// The answer may come with a text, which becomes the result of the step.
    pub comment: bool,
    /// Go on when nobody answers in time.
    pub silence_approves: bool,
}

/// A command ready to run: its data is in the environment, not in its text.
struct Script {
    text: String,
    environment: Vec<(String, String)>,
}

impl Step {
    pub(crate) fn new(
        run: Arc<Run>,
        scope: Arc<Scope>,
        node: PipelineNode,
        context: Context,
        session: Option<Session>,
    ) -> Self {
        let cancel = run.cancel.clone();
        Self { run, scope, node, context, session, cancel, inside: Default::default() }
    }

    pub fn project_path(&self) -> &str {
        &self.run.project_path
    }

    /// How the run was asked for.
    pub fn how(&self) -> &How {
        &self.run.how
    }

    pub fn is_cancelled(&self) -> bool {
        self.run.is_cancelled() || *self.cancel.borrow()
    }

    /// Tell what an AI does.
    pub fn progress(&self, progress: Vec<Progress>) {
        self.run.progress(&self.scope.shown_id(&self.node), progress);
    }

    /// Show a line in the log of this step. Secrets are hidden.
    pub fn log(&self, line: impl AsRef<str>) {
        self.run.log(&self.scope.shown_id(&self.node), format!("{}{}", self.context.lane, line.as_ref()));
    }

    /// Time left, given the limits of the step and of what contains it.
    pub fn limit(&self) -> Option<Duration> {
        let remaining = self.context.deadline.map(|d| d.saturating_duration_since(self.run.now()));
        [self.node.timeout.map(Duration::from_secs), remaining].into_iter().flatten().min()
    }

    pub fn model(&self) -> Option<String> {
        let usual = || self.run.brief.as_ref().ok()?.model.clone();
        self.node.model.clone().or_else(|| self.context.default_model.clone()).or_else(usual)
    }

    /// What is known of the project, and how much of it this step receives. `usual`: when it
    /// does not say.
    pub fn brief(&self, usual: Share) -> Result<(&Brief, Share), String> {
        let share = match self.node.config.get("project").and_then(|v| v.as_str()) {
            Some("none") => Share::Nothing,
            Some("instructions") => Share::Instructions,
            Some("all") => Share::All,
            _ => usual,
        };
        if share == Share::Nothing {
            static NONE: LazyLock<Brief> = LazyLock::new(Brief::default);
            return Ok((&NONE, share));
        }
        self.run.brief.as_ref().map(|brief| (brief, share)).map_err(Clone::clone)
    }

    /// A failure that trying again would not change.
    pub fn refuse(&self, why: impl Into<String>) -> Outcome {
        let why = why.into();
        self.log(&why);
        Outcome { is_final: true, ..Outcome::new(NodeStatus::Failed, why) }
    }

    // --- Its texts, with variables, inputs and previous results in place ---

    pub fn text(&self) -> String {
        self.fill(&self.node.instructions)
    }

    /// Do not run the result as a command: see `script`.
    pub fn fill(&self, source: &str) -> String {
        substitute(source, &self.scope, &self.context)
    }

    /// The same, to decide something: a result that was not produced counts as empty, and one
    /// that no step can produce is an error.
    pub fn resolve(&self, source: &str) -> Result<String, String> {
        resolve(source, &self.scope, &self.context)
    }

    /// A setting of the node, `config.<key>` in its manifest.
    pub fn setting(&self, key: &str) -> Option<String> {
        match self.fill_all(self.node.config.get(key)?) {
            serde_json::Value::Null => None,
            serde_json::Value::String(s) => Some(s),
            other => Some(other.to_string()),
        }
    }

    fn fill_all(&self, value: &serde_json::Value) -> serde_json::Value {
        use serde_json::Value;
        match value {
            Value::String(text) => self.fill(text).into(),
            Value::Array(list) => list.iter().map(|v| self.fill_all(v)).collect(),
            Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), self.fill_all(v))).collect(),
            other => other.clone(),
        }
    }

    /// Put in place everything a text of the author mentions, each thing once: what is brought
    /// in is not read again. `put` receives what was found and the text before it.
    ///
    /// Unlike `fill`, the text may use secrets: never show the result.
    pub(crate) fn place(&self, source: &str, mut put: impl FnMut(&Reference, &str) -> Result<String, String>) -> Result<String, String> {
        const RESULT: &str = "{output.";
        let mut references = references(&self.run, &self.scope, source, &self.context)?;
        references.sort_by_key(|r| std::cmp::Reverse(r.text.len()));
        let mut text = String::new();
        let mut rest = source;
        while let Some(c) = rest.chars().next() {
            if matches!(c, '$' | '{') {
                if let Some(found) = references.iter().find(|r| rest.starts_with(&r.text)) {
                    text.push_str(&put(found, &text)?);
                    rest = &rest[found.text.len()..];
                    continue;
                }
                if let Some((name, end)) = rest.strip_prefix(RESULT).and_then(|r| r.split_once('}')) {
                    if !self.scope.gives(name) {
                        return Err(format!("{}{}}} is not the result of any step", RESULT, name));
                    }
                    // That step did not run
                    let nothing = Reference { text: String::new(), var: String::new(), value: String::new(), is_data: true };
                    text.push_str(&put(&nothing, &text)?);
                    rest = end;
                    continue;
                }
            }
            text.push(c);
            rest = &rest[c.len_utf8()..];
        }
        Ok(text)
    }

    /// Results of the steps linked to this one, in the order of the links. Those that gave
    /// nothing are left out, and so are those that only choose a way.
    pub fn sources(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let links = self.scope.pipeline.edges.iter().filter(|e| e.to == self.node.id && seen.insert(&e.from));
        let results = links.filter_map(|e| {
            let source = self.scope.nodes.get(&e.from)?;
            let chooses = nodes::find(&source.node_type).is_some_and(|k| !k.exits(source).is_empty());
            self.context.outputs.get(&e.from).filter(|o| !chooses && !o.is_empty()).cloned()
        });
        results.collect()
    }

    /// All of them, to tell if the step changed since a previous run.
    pub(crate) fn settings(&self) -> String {
        // In the same order whatever the one of the file.
        let mut keys: Vec<_> = self.node.config.keys().collect();
        keys.sort();
        keys.into_iter().filter_map(|k| Some(format!("{}={}\n", k, self.setting(k)?))).collect()
    }

    /// The text given to an AI, everything included.
    pub fn prompt(&self) -> String {
        prompt(&self.scope, &self.node, &self.context, self.session.as_ref())
    }

    // --- Commands ---

    /// The instructions as a bash command, once the rules of the project and the user agree.
    pub async fn script(&self) -> Result<Command, Outcome> {
        let Script { text, environment } = self.allowed_script().await?;
        let mut command = Command::new("bash");
        command.arg("-c").arg(text).envs(environment);
        Ok(command)
    }

    /// Run a command in the project, showing what it says. `reader` understands it.
    pub async fn execute(&self, mut command: Command, input: Option<String>, reader: Option<Box<dyn Reader>>) -> Outcome {
        command.current_dir(&self.run.project_path);
        let (run, shown, lane) = (self.run.clone(), self.scope.shown_id(&self.node), self.context.lane.clone());
        let log = move |said: Vec<Said>| {
            let (mut lines, mut progress) = (Vec::new(), Vec::new());
            for said in said {
                match said {
                    Said::Line(line) => lines.push(line),
                    Said::Progress(mut step) => {
                        if let Progress::Tool { tool } = &mut step {
                            tool.target = inside_project(&run.secrets.hide(&tool.target), &run.project_path);
                            lines.push(format!("[tool] {} {}", tool.name, tool.target).trim_end().to_string());
                        }
                        progress.push(step);
                    }
                }
            }
            run.show_lines(&shown, lines.iter().map(|l| format!("{}{}", lane, run.secrets.hide(l))).collect());
            run.progress(&shown, progress);
        };
        command.env(process::MARK, process::mark(&self.run.id, &self.scope.shown_id(&self.node)));
        process::run(command, input, reader, self.limit(), &self.cancel, log).await
    }

    /// Prepare a command and make sure that it may run: rules of the project, then the user.
    async fn allowed_script(&self) -> Result<Script, Outcome> {
        let Self { run, scope, node, context, .. } = self;
        let fail = |message: String| self.refuse(message);
        let references = references(run, scope, &node.instructions, context).map_err(fail)?;
        let script = prepare_script(scope, node, context, &references).map_err(fail)?;

        let policy = projects::policy(&run.project_path).map_err(fail)?;
        // As it will run, except for data: it is never read as a command, whatever it contains.
        let mut written = node.instructions.clone();
        let mut author: Vec<&Reference> = references.iter().filter(|r| !r.is_data && !r.var.starts_with("AF_SECRET_")).collect();
        author.sort_by_key(|r| std::cmp::Reverse(r.text.len()));
        for reference in author {
            written = written.replace(&reference.text, &reference.value);
        }
        let (mut action, mut why) = policy.check(&written);
        if action == Action::Allow {
            let mut data = references;
            for name in given_names(scope, context).into_keys() {
                for text in [format!("${}", name), format!("${{{}}}", name)] {
                    data.push(Reference { text, var: String::new(), value: String::new(), is_data: true });
                }
            }
            if shell::runs_data(&node.instructions, &data) {
                action = Action::Ask;
                why = "runs text that comes from a previous step or an input".into();
            }
        }
        self.permit(action, why, &substitute(&node.instructions, scope, context)).await?;
        Ok(script)
    }

    /// Go on, stop, or ask the user, who sees `what` is about to be done. Once is enough for the
    /// same thing in a run.
    pub(crate) async fn permit(&self, action: Action, why: String, what: &str) -> Result<(), Outcome> {
        match action {
            Action::Allow => return Ok(()),
            Action::Block => return Err(self.refuse(format!("Blocked by the rules of this project: {}", why))),
            Action::Ask => {}
        }
        let run = &self.run;
        let asked = run.secrets.hide(what);
        if run.confirmed.lock().unwrap_or_else(|e| e.into_inner()).contains(&asked) {
            return Ok(());
        }
        let remaining = self.context.deadline.map(|d| d.saturating_duration_since(self.run.now()));
        let preview = text::head(&asked, MAX_PREVIEW);
        let cut = if preview.len() < asked.len() { "\n[…] The end is not shown" } else { "" };
        let command = Some(format!("{}{}", preview, cut));
        let outcome = self.ask(Ask { limit: remaining, reason: Some(why), command, ..Default::default() }).await;
        if outcome.status != NodeStatus::Success {
            return Err(Outcome { is_final: true, ..outcome });
        }
        run.confirmed.lock().unwrap_or_else(|e| e.into_inner()).insert(asked);
        Ok(())
    }

    /// Wait, unless the run is cancelled or the time is up.
    pub async fn sleep(&self, time: Duration) -> Outcome {
        let (time, in_time) = match self.limit() {
            Some(limit) if limit < time => (limit, false),
            _ => (time, true),
        };
        tokio::select! {
            _ = tokio::time::sleep(time) => {}
            _ = cancelled(&self.cancel) => return Outcome::new(NodeStatus::Cancelled, "Cancelled"),
        }
        if in_time {
            Outcome::new(NodeStatus::Success, "")
        } else {
            self.refuse("The time allowed to this step is over")
        }
    }

    // --- Questions ---

    /// Ask the user, who answers in the window. The result is the comment, if there is one.
    pub async fn ask(&self, ask: Ask) -> Outcome {
        let Self { run, scope, node, context, .. } = self;
        let shown = scope.shown_id(node);
        let request = format!("{}{}", context.key_prefix, node.id);
        self.log(format!("Waiting for approval: {}", node.name));
        let (answer, answered) = tokio::sync::oneshot::channel::<Answer>();
        let [message, reason, command] = [&ask.message, &ask.reason, &ask.command].map(|t| t.as_ref().map(|t| run.secrets.hide(t)));
        // A question that cannot be recorded is still asked: the answer is what matters.
        let why = reason.as_deref().or(message.as_deref());
        let recorded = db::open_approval(&run.pool, &run.id, (&shown, &node.name), why, command.as_deref()).await;
        let until = ask.limit.map(|limit| (chrono::Utc::now() + limit).to_rfc3339());
        let question = serde_json::json!({
            "run_id": run.id, "request_id": request, "node_id": shown, "name": node.name,
            "message": message, "reason": reason, "command": command,
            "comment": ask.comment, "asked_at": chrono::Utc::now().to_rfc3339(), "until": until, "silence_approves": ask.silence_approves,
        });
        if let Some(active) = run.active.lock().await.as_mut() {
            active.questions.insert(request.clone(), Question { answer, asked: question.clone() });
            run.journal.send("approval-requested", question);
        }
        let time_is_up = async {
            match ask.limit {
                Some(limit) => tokio::time::sleep(limit).await,
                None => std::future::pending().await,
            }
        };
        let mut comment = String::new();
        let (status, said, decision) = tokio::select! {
            answer = answered => {
                let approved = answer.is_ok_and(|a| {
                    comment = run.secrets.hide(a.comment.trim());
                    a.approved
                });
                if approved { (NodeStatus::Success, "Approved", Some("approved")) } else { (NodeStatus::Failed, "Rejected", Some("rejected")) }
            }
            _ = time_is_up => if ask.silence_approves {
                (NodeStatus::Success, "No answer in time: approved", Some("approved without an answer"))
            } else {
                (NodeStatus::Failed, "No answer in time", Some("no answer"))
            },
            _ = cancelled(&self.cancel) => (NodeStatus::Cancelled, "Cancelled", None),
        };
        let closed = match (recorded, decision) {
            (Ok(id), Some(decision)) => {
                db::close_approval(&run.pool, id, decision, Some(comment.as_str()).filter(|c| !c.is_empty())).await
            }
            (recorded, _) => recorded.map(drop),
        };
        if let Err(e) = closed {
            log::error!("A question is missing from the history: {}", e);
        }
        if let Some(active) = run.active.lock().await.as_mut() {
            active.questions.remove(&request);
        }
        self.log(if comment.is_empty() { said.to_string() } else { format!("{}: {}", said, comment) });
        Outcome::new(status, comment)
    }

    // --- Groups ---

    pub fn children(&self) -> Vec<String> {
        self.scope.children(&self.node)
    }

    /// Run the children of this group. `in_sequence`: one at a time.
    pub(crate) async fn run_children(&self, context: Context, in_sequence: bool) -> Done {
        run_graph(&self.run, &self.scope, &self.children(), context, in_sequence).await
    }

    /// The results of a group are those of what it contains.
    pub(crate) fn keep(&self, done: Done) {
        *self.inside.lock().unwrap_or_else(|e| e.into_inner()) = done;
    }
}

/// A file of the project, without the path of the project.
fn inside_project(target: &str, project_path: &str) -> String {
    let inside = target.strip_prefix(project_path).map(|rest| rest.trim_start_matches(['/', '\\']));
    inside.filter(|rest| !rest.is_empty()).unwrap_or(target).to_string()
}

/// Longest names first, so that `$KEY` does not eat the start of `$KEY_2`.
fn by_length(map: &HashMap<String, String>) -> Vec<(&String, &String)> {
    let mut entries: Vec<_> = map.iter().collect();
    entries.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(b.0)));
    entries
}

fn substitute(source: &str, scope: &Scope, context: &Context) -> String {
    let mut result = source.to_string();
    for (k, v) in by_length(&context.variables) {
        result = result.replace(&format!("${}", k), v).replace(&format!("${{{}}}", k), v);
    }
    for (k, v) in by_length(&scope.inputs) {
        result = result.replace(&format!("{{input.{}}}", k), v).replace(&format!("{{{}}}", k), v);
    }
    for (k, v) in by_length(&context.outputs) {
        result = result.replace(&format!("{{output.{}}}", k), v);
    }
    result
}

/// See `Step::resolve`.
pub(crate) fn resolve(source: &str, scope: &Scope, context: &Context) -> Result<String, String> {
    const START: &str = "{output.";
    let mut known = String::new();
    let mut rest = source;
    while let Some((before, after)) = rest.split_once(START) {
        known.push_str(before);
        let Some((name, end)) = after.split_once('}') else {
            known.push_str(START);
            rest = after;
            break;
        };
        if context.outputs.contains_key(name) {
            known.push_str(&format!("{}{}}}", START, name));
        } else if !scope.gives(name) {
            return Err(format!("{}{}}} is not the result of any step", START, name));
        }
        rest = end;
    }
    known.push_str(rest);
    Ok(substitute(&known, scope, context))
}

fn prompt(scope: &Scope, node: &PipelineNode, context: &Context, session: Option<&Session>) -> String {
    // Before data is added: what a previous step wrote cannot ask for a secret.
    let mut own = node.instructions.clone();
    let secrets = secrets::used_in(&own);
    for name in &secrets {
        let var = format!("${}", secrets::var_of(name));
        own = own.replace(&format!("${{secret.{}}}", name), &var);
    }
    let mut longest_first: Vec<&String> = secrets.iter().collect();
    longest_first.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for name in longest_first {
        own = own.replace(&format!("$secret.{}", name), &format!("${}", secrets::var_of(name)));
    }
    let mut result = substitute(&own, scope, context);
    if !secrets.is_empty() {
        let vars: Vec<String> = secrets.iter().map(|name| secrets::var_of(name)).collect();
        result.push_str(&format!(
            "\n\n--- Secrets ---\nThese variables of the environment hold secrets: {}. Use them by name in commands. Never display their value.",
            vars.join(", ")
        ));
    }
    let inputs: Vec<String> = node
        .inputs
        .iter()
        .filter_map(|key| {
            let value = scope
                .inputs
                .get(key)
                .or_else(|| context.outputs.get(key))
                .or_else(|| context.variables.get(key))?;
            (!value.is_empty()).then(|| format!("{}: {}", key, value))
        })
        .collect();
    if !inputs.is_empty() {
        result.push_str("\n\n--- Pipeline Inputs ---\n");
        result.push_str(&inputs.join("\n"));
    }

    let mut seen = HashSet::new();
    let previous: Vec<String> = scope
        .pipeline
        .edges
        .iter()
        // A continued conversation already holds the results of its own steps, not the others.
        .filter(|e| e.to == node.id && !session.is_some_and(|s| s.steps.contains(&e.from)))
        .filter(|e| seen.insert(&e.from))
        .filter_map(|e| {
            let output = context.outputs.get(&e.from).filter(|o| !o.is_empty())?;
            let kept = text::tail(output, MAX_CONTEXT);
            let mark = if kept.len() < output.len() { "[truncated]\n" } else { "" };
            Some(format!("[{}]:\n{}{}", e.from, mark, kept))
        })
        .collect();
    if !previous.is_empty() {
        result.push_str("\n\n--- Previous Step Results ---\n");
        result.push_str(&previous.join("\n\n"));
    }

    if !node.outputs.is_empty() {
        let fields: Vec<String> = node.outputs.iter().map(|k| format!("\"{}\": \"...\"", k)).collect();
        result.push_str(&format!("\n\nAt the end, output:\n--- OUTPUTS ---\n{{{}}}", fields.join(", ")));
    }
    result
}

/// Everything a text of the author can refer to.
fn references(run: &Run, scope: &Scope, source: &str, context: &Context) -> Result<Vec<Reference>, String> {
    let is_name = |s: &str| {
        !s.starts_with(|c: char| c.is_ascii_digit()) && !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let mut taken = HashSet::new();
    let mut var_for = |kind: &str, key: &str| {
        let slug: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let mut var = format!("AF_{}_{}", kind, slug);
        while !taken.insert(var.clone()) {
            var.push('_');
        }
        var
    };
    let mut references = Vec::new();
    let mut add = |texts: Vec<String>, var: String, value: &str, is_data: bool| {
        let value = value.replace('\0', "");
        references.extend(texts.into_iter().map(|text| Reference { text, var: var.clone(), value: value.clone(), is_data }));
    };
    for (key, value) in by_length(&context.variables) {
        let var = if is_name(key) { key.clone() } else { var_for("VAR", key) };
        let is_data = context.given.contains(key) || (key == "LOOP_ITEM" && context.iteration.is_some());
        add(vec![format!("${}", key), format!("${{{}}}", key)], var, value, is_data);
    }
    for (key, value) in by_length(&scope.inputs) {
        let mut texts = vec![format!("{{input.{}}}", key), format!("{{{}}}", key)];
        if !context.variables.contains_key(key) {
            texts.push(format!("${{{}}}", key));
        }
        add(texts, var_for("INPUT", key), value, true);
    }
    for (key, value) in by_length(&context.outputs) {
        add(vec![format!("{{output.{}}}", key)], var_for("OUTPUT", key), value, true);
    }
    for name in secrets::used_in(source) {
        let value = run.secrets.get(&name)?;
        add(vec![format!("$secret.{}", name), format!("${{secret.{}}}", name)], secrets::var_of(&name), value, false);
    }
    Ok(references)
}

fn prepare_script(scope: &Scope, node: &PipelineNode, context: &Context, references: &[Reference]) -> Result<Script, String> {
    let (text, used) = shell::prepare(&node.instructions, references)?;
    if let Some(found) = used.iter().find(|f| f.place == Place::Command && shell::has_syntax(&f.reference.value)) {
        let name = &found.reference.text;
        return Err(format!("{} holds a whole command line. To run it, write: eval \"{}\"", name, name));
    }
    // For the programs that the script starts. What it uses itself comes after, and wins.
    let mut environment = Vec::new();
    let mut size = 0;
    let variables = context.variables.iter().filter(|(k, _)| !k.is_empty() && !k.contains(['=', '\0']));
    let variables = variables.map(|(k, v)| (k.clone(), v.replace('\0', "")));
    for (name, value) in variables.chain(given_names(scope, context)) {
        if value.len() <= MAX_VALUE && size + value.len() <= MAX_ENVIRONMENT {
            size += value.len();
            environment.push((name, value));
        }
    }
    for found in used {
        let Reference { text, var, value, .. } = found.reference;
        if value.len() > MAX_VALUE {
            return Err(format!(
                "{} is too large to be given to a command ({} KB). Write it to a file in the step that produces it",
                text, value.len() / 1024
            ));
        }
        environment.push((var.clone(), value.clone()));
    }
    Ok(Script { text, environment })
}

/// Inputs and previous results, for scripts: `$BRANCH_NAME`, `$WORKTREE_PATH`… Only under
/// names chosen in the pipeline: a result must not be able to replace `$PATH`.
fn given_names(scope: &Scope, context: &Context) -> HashMap<String, String> {
    let mut chosen: HashSet<String> = HashSet::new();
    for node in &scope.pipeline.nodes {
        chosen.extend(graph::names_given(node));
    }
    let outputs = context.outputs.iter().filter(|(k, _)| chosen.contains(*k));
    let all = scope.inputs.iter().chain(outputs);
    all.map(|(k, v)| (to_env_var_name(k), v.replace('\0', "")))
        .filter(|(k, _)| !k.is_empty() && !k.contains(['=', '\0']) && !RESERVED.contains(&k.as_str()))
        .collect()
}
