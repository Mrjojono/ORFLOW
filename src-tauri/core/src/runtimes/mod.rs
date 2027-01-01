//! The programs that do the work of an agent: they read the project, change its files, use
//! tools. The engine knows none of them by name.
//!
//! To add one: write its file here, and add it to `all`.

mod claude_code;

use crate::policy::Policy;
use crate::process::{self, Reader};
use crate::text;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

/// Longest time to say a version, or whether someone is signed in.
const PATIENCE: Duration = Duration::from_secs(20);

pub trait Runtime: Send + Sync {
    /// Never change it: settings refer to it.
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    /// The command to look for on this computer.
    fn program(&self) -> &'static str;
    fn how_to_install(&self) -> &'static str;
    fn how_to_sign_in(&self) -> &'static str;

    /// The command that does this work. It reads what it has to do from its input, works in
    /// the folder it is started in, and is held to the rules of the project.
    fn command(&self, program: &str, work: &Work, policy: &Policy) -> Command;

    /// Understands what that command says.
    fn reader(&self) -> Box<dyn Reader>;

    /// Names of the tools it was given besides its own, in this project.
    fn tools(&self, project_path: &str) -> HashSet<String>;

    /// Arguments that ask if someone is signed in, without asking anything to a model.
    fn sign_in_question(&self) -> &'static [&'static str];

    /// What the answer means.
    fn sign_in(&self, answer: &str) -> SignIn;
}

/// What an agent is asked, besides its instructions.
#[derive(Default)]
pub struct Work<'a> {
    pub agent: Option<&'a str>,
    pub model: Option<&'a str>,
    /// A conversation to continue.
    pub session: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SignIn {
    Yes,
    No,
    /// This version of the program does not say.
    Unknown,
}

pub fn all() -> &'static [&'static dyn Runtime] {
    &[&claude_code::ClaudeCode]
}

/// The one that does the work of a step that does not choose.
pub fn usual() -> &'static dyn Runtime {
    all()[0]
}

/// The program to start for what the settings say. An app opened from a menu does not find it
/// by its name alone: it is looked for as `test` does, so that both agree.
pub fn to_start(typed: &str) -> String {
    let name = usual().program();
    started(typed, name, locate(name))
}

fn started(typed: &str, name: &str, found: Option<PathBuf>) -> String {
    match typed.trim() {
        typed if typed.is_empty() || typed == name => found.map_or_else(|| name.to_string(), |path| path.to_string_lossy().into_owned()),
        typed => typed.to_string(),
    }
}

pub fn find(id: &str) -> Result<&'static dyn Runtime, String> {
    all().iter().copied().find(|r| r.id() == id).ok_or_else(|| format!("This version of AgentFlow does not know the agent '{}'", id))
}

/// A program, for the interface.
#[derive(Debug, Serialize)]
pub struct About {
    pub id: &'static str,
    name: &'static str,
    program: &'static str,
    how_to_install: &'static str,
    how_to_sign_in: &'static str,
}

pub fn about() -> Vec<About> {
    let about = |r: &&dyn Runtime| About {
        id: r.id(),
        name: r.name(),
        program: r.program(),
        how_to_install: r.how_to_install(),
        how_to_sign_in: r.how_to_sign_in(),
    };
    all().iter().map(about).collect()
}

/// A program that answers on this computer.
#[derive(Debug, Serialize)]
pub struct Found {
    pub path: String,
    pub version: String,
    pub signed_in: SignIn,
}

/// Look at a program, without asking anything to a model: nothing is paid for. An empty
/// `path` is looked for.
pub async fn test(id: &str, path: &str) -> Result<Found, String> {
    let runtime = find(id)?;
    let path = match path.trim() {
        "" => locate(runtime.program()).ok_or_else(|| format!("{} was not found on this computer", runtime.name()))?,
        path => path.into(),
    };
    let program = path.to_string_lossy().into_owned();
    let version = version(&program).await?;
    let question = runtime.sign_in_question();
    // A version that does not know this command could take it for a question to a model
    let knows = match question {
        [] => false,
        [command, ..] => ask(&path, &[command, "--help"]).await.is_ok_and(|help| question.get(1).is_none_or(|word| names(&help, word))),
    };
    let signed_in = if knows { runtime.sign_in(&ask(&path, question).await.unwrap_or_else(|e| e)) } else { SignIn::Unknown };
    Ok(Found { path: program, version, signed_in })
}

pub async fn version(program: &str) -> Result<String, String> {
    let said = ask(Path::new(program), &["--version"]).await?;
    Ok(said.lines().next().unwrap_or_default().trim().to_string())
}

/// Is this word the name of a command, in a text of help?
fn names(help: &str, word: &str) -> bool {
    help.lines().any(|line| line.starts_with(' ') && line.split_whitespace().next() == Some(word))
}

/// What the program says, out of any project: it could read its settings. Failing is an
/// answer for some: it is returned as an error.
async fn ask(path: &Path, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(path);
    command.args(args).current_dir(std::env::temp_dir());
    let (_keep, never) = tokio::sync::watch::channel(false);
    let done = process::run(command, None, None, Some(PATIENCE), &never, |_| {}).await;
    match done.exit_code {
        Some(0) => Ok(done.output),
        // Its own answer, when it has one
        Some(_) if !done.output.is_empty() => Err(done.output),
        Some(code) => Err(format!("The program stopped with the code {}", code)),
        None => Err(text::head(&done.output, 500).to_string()),
    }
}

/// Where a program is: in the `PATH`, or where installers usually put it. An app started from
/// a menu does not have the `PATH` of a terminal.
pub fn locate(program: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        ["exe", "cmd", "bat"].iter().map(|end| format!("{}.{}", program, end)).collect()
    } else {
        vec![program.to_string()]
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders = std::env::split_paths(&path).filter(|p| p.is_absolute()).chain(usual_folders(program));
    folders.flat_map(|folder| names.iter().map(move |name| folder.join(name)).collect::<Vec<_>>()).find(|file| is_program(file))
}

fn usual_folders(program: &str) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|h| !h.is_empty()).map(PathBuf::from);
    if let Some(home) = home {
        // One folder for each version of Node
        let nvm = std::env::var_os("NVM_DIR").map_or_else(|| home.join(".nvm"), PathBuf::from).join("versions/node");
        let fnm = home.join(".local/share/fnm/node-versions");
        for (versions, inside) in [(nvm, "bin"), (fnm, "installation/bin")] {
            let found = std::fs::read_dir(versions).into_iter().flatten().flatten();
            folders.extend(found.map(|version| version.path().join(inside)));
        }
        let own = format!(".{}/local", program);
        folders.extend([".bun/bin", ".npm-global/bin", own.as_str(), ".cargo/bin", ".local/bin"].map(|f| home.join(f)));
    }
    if let Some(data) = std::env::var_os("APPDATA").filter(|_| cfg!(windows)) {
        folders.push(PathBuf::from(data).join("npm"));
    }
    if cfg!(unix) {
        let system = ["/opt/homebrew/bin", "/home/linuxbrew/.linuxbrew/bin", "/usr/local/bin", "/usr/bin", "/snap/bin"];
        folders.extend(system.map(PathBuf::from));
    }
    folders
}

fn is_program(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    path.is_file()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::engine::NodeStatus;
    use crate::process::{Said, Told};

    /// Another program, with its own options and its own way to say things.
    struct Other;
    impl Runtime for Other {
        fn id(&self) -> &'static str {
            "other"
        }
        fn name(&self) -> &'static str {
            "Other"
        }
        fn program(&self) -> &'static str {
            "other"
        }
        fn how_to_install(&self) -> &'static str {
            ""
        }
        fn how_to_sign_in(&self) -> &'static str {
            ""
        }
        fn command(&self, program: &str, work: &Work, _: &Policy) -> Command {
            let mut command = Command::new(program);
            command.arg("work").args(work.model.map(|m| format!("model={m}")));
            command
        }
        fn reader(&self) -> Box<dyn Reader> {
            Box::new(Words)
        }
        fn tools(&self, _: &str) -> HashSet<String> {
            HashSet::new()
        }
        fn sign_in_question(&self) -> &'static [&'static str] {
            &[]
        }
        fn sign_in(&self, _: &str) -> SignIn {
            SignIn::Unknown
        }
    }

    struct Words;
    impl Reader for Words {
        fn line(&mut self, line: &str, told: &mut Told) -> Vec<Said> {
            match line.split_once(' ') {
                Some(("SAY", text)) => {
                    told.keep(text);
                    return vec![Said::Line(text.into())];
                }
                Some(("PAID", cost)) => told.cost_usd = cost.parse().ok(),
                Some(("TALK", id)) => told.session_id = Some(id.into()),
                Some(("FAILED", why)) => (told.failed, told.answer) = (true, Some(why.into())),
                _ => {}
            }
            Vec::new()
        }
    }

    struct Program(PathBuf);
    impl Drop for Program {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    impl Program {
        fn new(script: &str) -> Self {
            use std::os::unix::fs::PermissionsExt;
            let path = std::env::temp_dir().join(format!("agentflow-runtime-{}", uuid::Uuid::new_v4()));
            std::fs::write(&path, format!("#!/bin/bash\n{script}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            Self(path)
        }
        fn path(&self) -> &str {
            self.0.to_str().unwrap()
        }
    }

    #[tokio::test]
    async fn a_program_that_speaks_otherwise_can_do_the_work() {
        let program = Program::new(r#"read task; echo "SAY $2 does: $task"; echo PAID 0.25; echo TALK t-1; [ "$task" = no ] && echo FAILED "too hard"; exit 0"#);
        for (task, status, output) in [("the test", NodeStatus::Success, "model=m does: the test"), ("no", NodeStatus::Failed, "too hard")] {
            let command = Other.command(program.path(), &Work { model: Some("m"), ..Default::default() }, &Policy::default());
            let (_keep, never) = tokio::sync::watch::channel(false);
            let done = process::run(command, Some(format!("{task}\n")), Some(Other.reader()), Some(PATIENCE), &never, |_| {}).await;
            assert_eq!((done.status, done.output.as_str()), (status, output));
            assert_eq!((done.cost_usd, done.session_id.as_deref()), (Some(0.25), Some("t-1")));
        }
    }

    #[tokio::test]
    async fn a_program_is_tested_without_asking_a_model() {
        let fake = |status: &str| Program::new(&format!(
            r#"case "$*" in --version) echo "2.1 (Claude Code)";; "auth --help") echo "Commands:"; echo "  status [options]  Show it";; "auth status --json") {status};; *) echo PAID >&2; exit 9;; esac"#
        ));
        let yes = fake(r#"echo '{"loggedIn": true, "email": "someone@example.com"}'"#);
        let found = test("claude-code", yes.path()).await.unwrap();
        assert_eq!((found.version.as_str(), found.signed_in), ("2.1 (Claude Code)", SignIn::Yes));
        assert!(!serde_json::to_string(&found).unwrap().contains("someone"));
        let no = fake(r#"echo '{"loggedIn": false}'; echo warning >&2; exit 1"#);
        assert_eq!(test("claude-code", no.path()).await.unwrap().signed_in, SignIn::No);
        // An older one does not know the question, so it is not asked
        let old = Program::new(r#"[ "$1" = --version ] && echo 1.0 || { echo "$*" >> "$0.asked"; echo Usage; }"#);
        assert_eq!(test("claude-code", old.path()).await.unwrap().signed_in, SignIn::Unknown);
        let asked = PathBuf::from(format!("{}.asked", old.path()));
        assert_eq!(std::fs::read_to_string(&asked).unwrap(), "auth --help\n");
        std::fs::remove_file(asked).unwrap();
        let broken = Program::new("echo no node here >&2; exit 127");
        assert!(test("claude-code", broken.path()).await.is_err());
        assert!(test("claude-code", "/nowhere/claude").await.is_err() && test("lost", "").await.is_err());
    }

    #[test]
    fn the_program_that_starts_is_the_one_that_was_tested() {
        let found = || Some(PathBuf::from("/home/me/.bun/bin/claude"));
        for typed in ["", " ", "claude"] {
            assert_eq!(started(typed, "claude", found()), "/home/me/.bun/bin/claude");
            assert_eq!(started(typed, "claude", None), "claude");
        }
        assert_eq!(started("/opt/claude", "claude", found()), "/opt/claude");
    }

    #[test]
    fn only_a_program_is_found() {
        assert!(locate("sh").is_some_and(|p| p.is_absolute()) && locate("no-such-program-here").is_none());
        assert!(!is_program(Path::new("/etc/passwd")) && !is_program(Path::new("/tmp")));
    }
}
