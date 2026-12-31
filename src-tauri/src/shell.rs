//! Gives data to bash scripts without ever turning it into code.
//!
//! `{output.x}` in a script becomes `${AF_OUTPUT_x}`, a variable of the environment: bash
//! never reads its value as a command. Following quotes only serves to write a reference
//! that bash will expand; a mistake there could change a text, never run one.

/// Something a script can refer to.
#[derive(Debug, Clone)]
pub struct Reference {
    /// As written in the script: `{output.plan}`, `$BRANCH`…
    pub text: String,
    /// Variable of the environment that holds the value.
    pub var: String,
    pub value: String,
    /// Not written by the author of the pipeline: result of a step, input, item of a loop.
    pub is_data: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Context {
    /// Inside `$(…)`, `(…)` or backquotes, up to this character. Then where the command
    /// around it started.
    Nested(char, usize),
    Double,
}

/// Where a reference stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// It is the command to run: `$build_command`.
    Command,
    /// Bash cuts it at spaces: `echo $x`.
    Word,
    /// Kept in one piece: `"$x"`.
    Quoted,
}

#[derive(Debug)]
pub struct Found<'a> {
    pub reference: &'a Reference,
    pub at: usize,
    pub place: Place,
}

struct HereDoc {
    end: String,
    literal: bool,
    tabs: bool,
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The longest reference at the start of `rest`. `$KEY` is not the start of `$KEY_2`.
fn reference_at<'a>(rest: &str, references: &'a [Reference]) -> Option<&'a Reference> {
    let matches = |r: &&Reference| {
        rest.strip_prefix(r.text.as_str()).is_some_and(|after| {
            r.text.ends_with('}') || !after.starts_with(is_name)
        })
    };
    references.iter().filter(matches).max_by_key(|r| r.text.len())
}

pub fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(is_name))
}

pub fn is_keyword(word: &str) -> bool {
    matches!(word, "if" | "then" | "else" | "elif" | "do" | "while" | "until" | "!" | "time" | "{")
}

/// Rewrite a script so that it reads its data from the environment. Returns the references
/// it uses.
pub fn prepare<'a>(script: &str, references: &'a [Reference]) -> Result<(String, Vec<Found<'a>>), String> {
    let mut out = String::with_capacity(script.len());
    let mut used: Vec<Found> = Vec::new();
    let mut command_start = 0;
    let mut stack: Vec<Context> = Vec::new();
    let mut heredocs: Vec<HereDoc> = Vec::new();
    // Quote that takes everything literally: `'` for '…', `$` for $'…'.
    let mut literal: Option<char> = None;
    let mut word_start = true;
    let mut at = 0;

    while at < script.len() {
        let rest = &script[at..];
        let c = rest.chars().next().unwrap_or_default();

        if let Some(found) = reference_at(rest, references) {
            let var = format!("${{{}}}", found.var);
            match literal {
                Some('\'') => out.push_str(&format!("'\"{}\"'", var)),
                Some(_) => out.push_str(&format!("'\"{}\"$'", var)),
                None => out.push_str(&var),
            }
            let before = &script[command_start..at];
            let place = if literal.is_some() || stack.last() == Some(&Context::Double) {
                Place::Quoted
            } else if before.split_whitespace().all(|w| is_assignment(w) || is_keyword(w))
                && (before.is_empty() || before.ends_with(char::is_whitespace))
            {
                Place::Command
            } else {
                Place::Word
            };
            used.push(Found { reference: found, at, place });
            at += found.text.len();
            word_start = false;
            continue;
        }

        let mut taken = c.len_utf8();
        let in_double = stack.last() == Some(&Context::Double);
        if let Some(quote) = literal {
            if c == '\\' && quote == '$' {
                taken += rest[1..].chars().next().map_or(0, char::len_utf8);
            } else if c == '\'' {
                literal = None;
            }
        } else if c == '\\' {
            taken += rest[1..].chars().next().map_or(0, char::len_utf8);
        } else if c == '"' {
            if in_double { stack.pop(); } else { stack.push(Context::Double); }
        } else if rest.starts_with("$(") {
            stack.push(Context::Nested(')', command_start));
            taken = 2;
            command_start = at + 2;
        } else if c == '`' {
            if stack.iter().any(|c| matches!(c, Context::Nested('`', _))) {
                while let Some(closed) = stack.pop() {
                    if let Context::Nested('`', start) = closed {
                        command_start = start;
                        break;
                    }
                }
            } else {
                stack.push(Context::Nested('`', command_start));
                command_start = at + 1;
            }
        } else if in_double {
            // Nothing else is special between double quotes.
        } else if rest.starts_with("$'") {
            literal = Some('$');
            taken = 2;
        } else if c == '\'' {
            literal = Some('\'');
        } else if c == '(' {
            stack.push(Context::Nested(')', command_start));
            command_start = at + 1;
        } else if c == ')' {
            command_start = match stack.last() {
                Some(Context::Nested(')', start)) => *start,
                _ => at + 1, // a choice of `case`
            };
            if matches!(stack.last(), Some(Context::Nested(')', _))) {
                stack.pop();
            }
        } else if c == '#' && word_start {
            taken = rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("<<<") {
            taken = 3;
        } else if rest.starts_with("<<") {
            let (doc, length) = heredoc(rest);
            heredocs.push(doc);
            taken = length;
        } else if c == '\n' && !heredocs.is_empty() {
            out.push('\n');
            at += 1;
            for doc in std::mem::take(&mut heredocs) {
                at += copy_heredoc(&script[at..], &doc, references, &mut out, &mut used)?;
            }
            word_start = true;
            command_start = at;
            continue;
        } else if matches!(c, ';' | '|' | '&' | '\n') {
            command_start = at + 1;
        }
        out.push_str(&rest[..taken]);
        at += taken;
        word_start = c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | '`');
    }
    Ok((out, used))
}

/// Read `<<EOF`, `<<-EOF`, `<<'EOF'`… Returns it with its length.
fn heredoc(rest: &str) -> (HereDoc, usize) {
    let tabs = rest.starts_with("<<-");
    let start = if tabs { 3 } else { 2 };
    let spaces = rest[start..].len() - rest[start..].trim_start_matches([' ', '\t']).len();
    let word = &rest[start + spaces..];
    let length = word
        .find(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '<' | '>' | ')'))
        .unwrap_or(word.len());
    let word = &word[..length];
    let literal = word.contains(['\'', '"', '\\']);
    let end = word.replace(['\'', '"', '\\'], "");
    (HereDoc { end, literal, tabs }, start + spaces + length)
}

/// Copy the lines up to the end mark, included. Returns the length read.
fn copy_heredoc<'a>(
    rest: &str,
    doc: &HereDoc,
    references: &'a [Reference],
    out: &mut String,
    used: &mut Vec<Found<'a>>,
) -> Result<usize, String> {
    let mut read = 0;
    for line in rest.split_inclusive('\n') {
        read += line.len();
        let bare = line.trim_end_matches(['\n', '\r']);
        if (if doc.tabs { bare.trim_start_matches('\t') } else { bare }) == doc.end {
            out.push_str(line);
            break;
        }
        let mut at = 0;
        while at < line.len() {
            let rest = &line[at..];
            if let Some(found) = reference_at(rest, references) {
                if doc.literal {
                    return Err(format!(
                        "{} cannot be used inside <<'{}': bash replaces nothing there. Write <<{} without quotes",
                        found.text, doc.end, doc.end
                    ));
                }
                out.push_str(&format!("${{{}}}", found.var));
                used.push(Found { reference: found, at: read - line.len() + at, place: Place::Quoted });
                at += found.text.len();
                continue;
            }
            let length = |text: &str| text.chars().next().map_or(0, char::len_utf8);
            let taken = match rest.strip_prefix('\\') {
                Some(escaped) => 1 + length(escaped),
                None => length(rest),
            };
            out.push_str(&rest[..taken]);
            at += taken;
        }
    }
    Ok(read)
}

/// Does the value only make sense once read by bash? `npm run build && ./deploy.sh`
pub fn has_syntax(value: &str) -> bool {
    value.contains([';', '|', '&', '<', '>', '$', '`', '"', '\'', '(', ')', '\n'])
}

/// Older scripts had their variables pasted in: `$build_command` alone could hold a whole
/// command line. Write what that meant: `eval "$build_command"`. None if there is nothing
/// to change.
pub fn convert(script: &str, references: &[Reference]) -> Option<String> {
    let (_, used) = prepare(script, references).ok()?;
    let mut converted = script.to_string();
    let mut changed = false;
    for found in used.iter().rev().filter(|f| f.place == Place::Command) {
        let end = found.at + found.reference.text.len();
        let after = &script[end..];
        let after = &after[..after.find([';', '|', '&', '\n', ')', '`']).unwrap_or(after.len())];
        // `eval` reads its arguments a second time: only plain ones stay the same.
        let plain = |c: char| c.is_alphanumeric() || c.is_whitespace() || "_./=:@%+,-<>".contains(c);
        if after.chars().all(plain) && (after.is_empty() || after.starts_with(char::is_whitespace)) {
            converted.replace_range(found.at..end, &format!("eval \"{}\"", found.reference.text));
            changed = true;
        }
    }
    changed.then_some(converted)
}

/// The simple commands of a script, each as its words without quotes. An approximation, for
/// rules that prevent accidents.
pub fn commands(script: &str) -> Vec<Vec<String>> {
    script
        .replace("\\\n", " ")
        .split([';', '|', '&', '\n', '(', ')', '`'])
        .map(|part| {
            part.split_whitespace()
                .map(|word| word.replace(['"', '\'', '\\'], ""))
                .filter(|word| !word.is_empty() && word != "$" && word != "{" && word != "}")
                .collect::<Vec<_>>()
        })
        .filter(|words| !words.is_empty())
        .collect()
}

/// Does the script run a piece of data as code? Then its content decides what happens.
pub fn runs_data(script: &str, references: &[Reference]) -> bool {
    let data: Vec<&str> = references.iter().filter(|r| r.is_data).map(|r| r.text.as_str()).collect();
    let has_data = |text: &str| data.iter().any(|d| text.contains(d));
    if !has_data(script) {
        return false;
    }
    let base = |word: &str| word.rsplit('/').next().unwrap_or(word).to_string();
    let compares = ["-eq", "-ne", "-lt", "-le", "-gt", "-ge"];
    let interpreters =
        ["bash", "sh", "zsh", "dash", "ksh", "fish", "python", "python3", "node", "perl", "ruby", "php", "osascript"];
    let in_command = |words: Vec<String>| {
        if !words.iter().any(|w| has_data(w)) {
            return false;
        }
        let first = words.iter().find(|w| !is_assignment(w) && !is_keyword(w));
        first.is_some_and(|w| has_data(w))
            || words.iter().any(|w| {
                matches!(base(w).as_str(), "eval" | "let" | "declare" | "typeset" | "source" | "." | "ssh" | "xargs" | "trap")
            })
            || (words.iter().any(|w| interpreters.contains(&base(w).as_str()))
                && words.iter().any(|w| w.starts_with('-') && w.ends_with(['c', 'e', 'E', 'r'])))
            || words.iter().any(|w| w == "[[") && words.iter().any(|w| compares.contains(&w.as_str()))
    };
    // Calculations read names and indexes in the value they are given.
    let calculates = script.contains("((");
    let into_shell = script.split(['\n', ';']).any(|line| {
        has_data(line)
            && line.split('|').skip(1).any(|c| {
                c.split_whitespace().next().is_some_and(|w| interpreters.contains(&base(w).as_str()))
            })
    });
    calculates || into_shell || commands(script).into_iter().any(in_command)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTILE: &str = "x'; echo INJECTED; \"$(echo INJECTED)`echo INJECTED`\n&& echo INJECTED #";

    fn data(name: &str, value: &str) -> Reference {
        Reference { text: format!("{{output.{name}}}"), var: format!("AF_OUTPUT_{name}"), value: value.into(), is_data: true }
    }

    fn bash(script: &str, references: &[Reference]) -> String {
        let (script, used) = prepare(script, references).unwrap();
        let out = std::process::Command::new("bash")
            .args(["-c", &script])
            .envs(used.iter().map(|f| (&f.reference.var, &f.reference.value)))
            .output()
            .unwrap();
        assert!(out.status.success(), "{script}\n{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_string()
    }

    #[test]
    fn data_arrives_whole_and_is_never_run() {
        let refs = [data("a", HOSTILE)];
        for script in [
            r#"printf %s "{output.a}""#,
            r#"printf %s '{output.a}'"#,
            r#"printf %s $'{output.a}'"#,
            r#"printf %s "$(printf %s "{output.a}")""#,
            r#"printf %s "`printf %s '{output.a}'`""#,
            "cat <<EOF\n{output.a}\nEOF",
            "cat <<-  EOF; true\n\t{output.a}\n\tEOF\n",
            "# don't be fooled\nprintf %s \"{output.a}\"",
            "x=1; case $x in 1) printf %s \"{output.a}\";; esac",
        ] {
            assert_eq!(bash(script, &refs), HOSTILE, "{script}");
        }
        assert!(!bash("echo {output.a}", &refs).lines().any(|l| l == "INJECTED"));
    }

    #[test]
    fn text_around_references_is_kept() {
        let refs = [data("a", "1"), data("b", "é 2")];
        assert_eq!(bash(r#"echo "it's {output.a}" 'and "{output.b}"' it\'s "\"{output.a}\"""#, &refs), "it's 1 and \"é 2\" it's \"1\"");
        assert_eq!(bash("for i in {output.b}; do echo \"-$i\"; done", &refs), "-é\n-2");
        assert_eq!(bash("awk '{print $1}' <<< \"{output.b}\"", &refs), "é");
    }

    #[test]
    fn a_name_is_not_the_start_of_another() {
        let var = |n: &str, v: &str| Reference { text: format!("${n}"), var: n.into(), value: v.into(), is_data: false };
        let refs = [var("KEY", "one"), var("KEY_2", "two")];
        assert_eq!(bash("KEYS=three; echo $KEY $KEY_2 '$KEY' $KEYS \\$KEY", &refs), "one two one three $KEY");
    }

    #[test]
    fn a_literal_document_cannot_hold_data() {
        let error = prepare("cat <<'EOF'\n{output.a}\nEOF", &[data("a", "x")]).unwrap_err();
        assert!(error.contains("<<EOF without quotes"), "{error}");
        assert_eq!(bash("cat <<'EOF'\n$HOME it's\nEOF\necho {output.a}", &[data("a", "x")]), "$HOME it's\nx");
    }

    #[test]
    fn knows_where_a_reference_stands() {
        let refs = [data("a", "")];
        let place = |script: &str| prepare(script, &refs).unwrap().1[0].place;
        for script in ["{output.a}", "X=1 {output.a} b", "ls && {output.a}", "if {output.a}; then ls; fi", "x=$({output.a})", "ls\n{output.a}"] {
            assert_eq!(place(script), Place::Command, "{script}");
        }
        for script in ["echo {output.a}", "echo $(ls) {output.a}", "ls | grep {output.a}", "echo `ls` {output.a}", "./{output.a}"] {
            assert_eq!(place(script), Place::Word, "{script}");
        }
        for script in ["echo \"{output.a}\"", "'{output.a}'", "cat <<E\n{output.a}\nE"] {
            assert_eq!(place(script), Place::Quoted, "{script}");
        }
    }

    #[test]
    fn whole_commands_are_converted_and_keep_their_meaning() {
        let refs = [Reference { text: "$cmd".into(), var: "cmd".into(), value: "echo 'a  b' && echo c".into(), is_data: false }];
        let convert = |s: &str| convert(s, &refs);
        assert_eq!(convert("$cmd").as_deref(), Some("eval \"$cmd\""));
        assert_eq!(bash(&convert("$cmd; echo d > /dev/null").unwrap(), &refs), "a  b\nc");
        assert_eq!(convert("echo x && $cmd --flag || $cmd").as_deref(), Some("echo x && eval \"$cmd\" --flag || eval \"$cmd\""));
        for unchanged in ["echo $cmd", "echo \"$cmd\"", "eval \"$cmd\"", "$cmd \"$x\"", "npm test"] {
            assert_eq!(convert(unchanged), None, "{unchanged}");
        }
    }

    #[test]
    fn recognises_scripts_that_run_their_data() {
        let refs = [data("a", "")];
        for script in [
            "{output.a}", "FOO=1 {output.a}", "if true; then {output.a}; fi", "eval \"{output.a}\"", "bash -c '{output.a}'",
            "/usr/bin/python3 -c \"print('{output.a}')\"", "echo $(( {output.a} + 1 ))", "[[ {output.a} -eq 1 ]]",
            "echo \"{output.a}\" | sh", "ssh host \"{output.a}\"",
        ] {
            assert!(runs_data(script, &refs), "{script}");
        }
        for script in [
            "echo {output.a}", "git commit -m \"{output.a}\"", "X={output.a} make", "[ \"{output.a}\" = ok ]", "bash build.sh {output.a}",
            "eval \"$CMD\"; echo {output.a}", "npm test", "echo {output.a} | grep x", "[[ \"{output.a}\" == ok ]]",
        ] {
            assert!(!runs_data(script, &refs), "{script}");
        }
    }
}
