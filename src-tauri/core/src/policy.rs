//! What a project may do by itself: allowed, to confirm, or blocked.
//!
//! These rules prevent accidents. They do not stop a script written to get around them:
//! that is what trusting a project, or not, is for.

use crate::shell;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Allow,
    Ask,
    Block,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// Words of a command, `*` standing for anything: `git push`, `rm -*r*`. For an HTTP request:
    /// `POST https://example.com/*`.
    pub pattern: String,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    pub rules: Vec<Rule>,
    /// Commands that no rule mentions.
    pub otherwise: Action,
    /// Permission mode given to Claude. None: the user's own Claude settings.
    #[serde(default)]
    pub claude_mode: Option<String>,
}

const TO_CONFIRM: &[&str] = &[
    "git push", "git reset --hard", "git clean", "git branch -D", "rm -*r*", "sudo", "*deploy*", "npm publish",
    "cargo publish", "docker push", "gh pr merge", "gh release", "terraform apply", "terraform destroy",
    "kubectl apply", "kubectl delete", "mkfs*", "dd", "DELETE",
];
/// Programs that run the command given to them.
const LAUNCHERS: &[&str] = &[
    "sudo", "doas", "env", "xargs", "nohup", "exec", "command", "time", "timeout", "find", "watch", "eval", "bash", "sh",
    "zsh", "ssh", "npm", "npx", "pnpm", "yarn", "bun", "make", "just",
];
const CLAUDE_MODES: &[&str] = &["plan", "acceptEdits"];

impl Default for Policy {
    fn default() -> Self {
        let rule = |p: &&str| Rule { pattern: p.to_string(), action: Action::Ask };
        Self { rules: TO_CONFIRM.iter().map(rule).collect(), otherwise: Action::Allow, claude_mode: None }
    }
}

fn matches_word(pattern: &str, word: &str) -> bool {
    let Some((start, rest)) = pattern.split_once('*') else { return pattern == word };
    let Some(mut word) = word.strip_prefix(start) else { return false };
    let mut parts: Vec<&str> = rest.split('*').collect();
    let end = parts.pop().unwrap_or_default();
    for part in parts {
        match word.find(part) {
            Some(i) => word = &word[i + part.len()..],
            None => return false,
        }
    }
    word.ends_with(end)
}

fn matches_command(pattern: &str, words: &[String]) -> bool {
    let mut pattern = pattern.split_whitespace();
    let Some(program) = pattern.next() else { return false };
    let rest: Vec<&str> = pattern.collect();
    let base = |word: &str| word.rsplit('/').next().unwrap_or(word).to_string();
    // Only words that are run count: `git commit -m "sudo"` runs no sudo.
    let mut launched = false;
    let mut runs = Vec::new();
    for (i, word) in words.iter().enumerate() {
        runs.push(i);
        launched |= LAUNCHERS.contains(&base(word).as_str());
        if !launched && !shell::is_assignment(word) && !shell::is_keyword(word) {
            break;
        }
    }
    runs.into_iter().any(|i| {
        if !matches_word(program, &base(&words[i])) {
            return false;
        }
        let mut at = i + 1;
        rest.iter().all(|expected| {
            // Options, with their value, can come before the word: `git -C folder push`.
            let is_option = expected.starts_with('-');
            while at < words.len() && !matches_word(expected, &words[at]) {
                let after_option = at > i + 1 && words[at - 1].starts_with('-');
                if !is_option && !words[at].starts_with('-') && !after_option {
                    return false;
                }
                at += 1;
            }
            at += 1;
            at <= words.len()
        })
    })
}

impl Policy {
    /// Rules that cannot work are refused instead of being silently useless.
    pub fn validate(&self) -> Result<(), String> {
        for rule in &self.rules {
            if rule.pattern.trim().is_empty() {
                return Err("A rule is empty".into());
            }
            if rule.pattern.contains(['(', ')', ',', ';', '|', '&', '"', '\'']) {
                return Err(format!("'{}': write one command per rule, without punctuation", rule.pattern));
            }
        }
        match self.claude_mode.as_deref() {
            Some(mode) if !CLAUDE_MODES.contains(&mode) => Err(format!("Unknown Claude mode '{}'", mode)),
            _ => Ok(()),
        }
    }

    /// The strictest answer over all the commands of a script, and the reason.
    pub fn check(&self, script: &str) -> (Action, String) {
        let mut worst = (Action::Allow, String::new());
        for words in shell::commands(script) {
            let of = |action: Action| {
                self.rules.iter().find(|r| r.action == action && matches_command(&r.pattern, &words))
            };
            let found = if let Some(rule) = of(Action::Block) {
                (Action::Block, format!("contains '{}'", rule.pattern))
            } else if of(Action::Allow).is_some() {
                continue;
            } else if let Some(rule) = of(Action::Ask) {
                (Action::Ask, format!("contains '{}'", rule.pattern))
            } else {
                (self.otherwise, "has no rule in this project, where every other command asks first".to_string())
            };
            if found.0 > worst.0 {
                worst = found;
            }
        }
        worst
    }

    /// Options that hold the Claude CLI to the same rules. Nobody is there to answer it
    /// during a run: what should be confirmed is refused too. Claude Code has no exception to
    /// a refusal: when everything else is confirmed, it runs no command at all.
    pub fn claude_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(mode) = &self.claude_mode {
            args.extend(["--permission-mode".to_string(), mode.clone()]);
        }
        let refused = self.rules.iter().filter(|r| r.action != Action::Allow);
        let mut refused: Vec<String> = refused.map(|r| format!("Bash({} *)", r.pattern.trim())).collect();
        if self.otherwise != Action::Allow {
            refused = vec!["Bash".to_string()];
        }
        if !refused.is_empty() {
            args.extend(["--disallowedTools".to_string(), refused.join(",")]);
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_commands_are_confirmed_by_default() {
        let policy = Policy::default();
        for script in [
            "git push", "npm test && git push origin main", "git -C sub push", "git --no-pager push", "rm -rf build",
            "rm --recursive x", "cd a; /bin/rm -fr b", "echo $(git push)", "FOO=1 sudo ls", "./deploy.sh", "npm run deploy:prod",
            "git \\\n push", "git reset --hard", "git reset HEAD --hard", "find . | xargs rm -r",
            "if true; then git push; fi", "bash -c 'git push'", "eval \"git push\"",
        ] {
            assert_eq!(policy.check(script).0, Action::Ask, "{script}");
        }
        for script in [
            "npm test", "git status", "git commit -m 'feat: push notifications'", "echo deploy", "git commit -m 'sudo rm -rf'", "rm file", "git reset HEAD~1", "git branch -d old",
        ] {
            assert_eq!(policy.check(script).0, Action::Allow, "{script}");
        }
    }

    #[test]
    fn the_strictest_rule_wins_and_an_exception_covers_only_its_command() {
        let rule = |pattern: &str, action| Rule { pattern: pattern.into(), action };
        let mut policy = Policy::default();
        policy.rules.push(rule("git push origin dev", Action::Allow));
        policy.rules.push(rule("git push --force", Action::Block));
        let check = |s: &str| policy.check(s).0;
        assert_eq!(check("git push origin dev"), Action::Allow);
        assert_eq!(check("git push origin main"), Action::Ask);
        assert_eq!(check("git push origin dev; git push origin main"), Action::Ask);
        assert_eq!(check("git push origin dev --force"), Action::Block);
        let strict = Policy { rules: vec![rule("npm test", Action::Allow)], otherwise: Action::Ask, claude_mode: None };
        assert_eq!((strict.check("npm test").0, strict.check("ls").0), (Action::Allow, Action::Ask));
    }

    /// Shown after "This command".
    #[test]
    fn the_reason_ends_a_sentence() {
        let strict = Policy { otherwise: Action::Ask, ..Policy::default() };
        assert_eq!(strict.check("make").1, "has no rule in this project, where every other command asks first");
        assert_eq!(strict.check("git push").1, "contains 'git push'");
    }

    #[test]
    fn claude_gets_the_same_rules() {
        let policy = Policy {
            rules: vec![
                Rule { pattern: "git push".into(), action: Action::Ask },
                Rule { pattern: "sudo".into(), action: Action::Block },
                Rule { pattern: "ls".into(), action: Action::Allow },
            ],
            otherwise: Action::Allow,
            claude_mode: Some("acceptEdits".into()),
        };
        assert_eq!(policy.claude_args(), ["--permission-mode", "acceptEdits", "--disallowedTools", "Bash(git push *),Bash(sudo *)"]);
        // What no rule mentions is confirmed too, so refused: a list of some commands would say nothing of the others
        let strict = Policy { otherwise: Action::Ask, ..policy.clone() };
        assert_eq!(strict.claude_args()[2..], ["--disallowedTools", "Bash"]);
        assert!(Policy { claude_mode: Some("bypassPermissions".into()), ..policy }.validate().is_err());
    }
}
