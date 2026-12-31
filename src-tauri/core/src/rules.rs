//! Conditions that the user writes without code: a value, a test, what to compare it with.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// A test, as the interface shows it.
#[derive(Debug, Clone, Serialize)]
pub struct Test {
    pub id: &'static str,
    pub label: &'static str,
    /// Compares with something.
    pub with: bool,
}

const fn test(id: &'static str, label: &'static str, with: bool) -> Test {
    Test { id, label, with }
}

pub const TESTS: &[Test] = &[
    test("is", "is", true),
    test("is_not", "is not", true),
    test("contains", "contains", true),
    test("contains_not", "does not contain", true),
    test("starts_with", "starts with", true),
    test("ends_with", "ends with", true),
    test("empty", "is empty", false),
    test("not_empty", "is not empty", false),
    test("more", "is more than", true),
    test("less", "is less than", true),
    test("at_least", "is at least", true),
    test("at_most", "is at most", true),
    test("matches", "matches the pattern", true),
];

#[derive(Debug, Clone, Deserialize)]
pub struct Rule {
    #[serde(default, deserialize_with = "any_text")]
    pub value: String,
    pub test: String,
    #[serde(default, deserialize_with = "any_text")]
    pub with: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Rules {
    /// One true rule is enough. Otherwise they must all be.
    #[serde(default)]
    pub any: bool,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

/// Numbers and yes/no are written without quotes by people and by AIs.
fn any_text<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(from)? {
        Value::Null => String::new(),
        Value::String(text) => text,
        other => other.to_string(),
    })
}

fn known(id: &str) -> Result<&'static Test, String> {
    TESTS.iter().find(|t| t.id == id).ok_or_else(|| format!("unknown test '{}'", id))
}

impl Rules {
    pub fn read(value: Option<&Value>) -> Result<Self, String> {
        let value = value.cloned().unwrap_or_else(|| serde_json::json!({}));
        serde_json::from_value(value).map_err(|e| format!("its condition cannot be read: {}", e))
    }

    /// Can it decide? Asked before a run starts.
    pub fn check(&self) -> Result<(), String> {
        if self.rules.is_empty() {
            return Err("no condition chosen".into());
        }
        for rule in &self.rules {
            let test = known(&rule.test)?;
            if rule.value.trim().is_empty() {
                return Err("a condition has no value to look at".into());
            }
            // With a variable inside, it is only known when it runs.
            if test.id == "matches" && !rule.with.contains(['$', '{']) {
                pattern(&rule.with)?;
            }
        }
        Ok(())
    }

    /// `fill` puts the data in place, `say` tells what was compared.
    pub fn decide(&self, fill: impl Fn(&str) -> Result<String, String>, say: impl Fn(String)) -> Result<bool, String> {
        self.check()?;
        let mut all = true;
        for rule in &self.rules {
            let test = known(&rule.test)?;
            let (value, with) = (fill(&rule.value)?, fill(&rule.with)?);
            let holds = holds(test.id, &value, &with)?;
            let compared = if test.with { format!(" \"{}\"", short(&with)) } else { String::new() };
            say(format!("\"{}\" {}{}: {}", short(&value), test.label, compared, if holds { "yes" } else { "no" }));
            if holds && self.any {
                return Ok(true);
            }
            all &= holds;
        }
        Ok(all && !self.any)
    }
}

fn short(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or("");
    let cut: String = line.chars().take(60).collect();
    if cut.len() < text.trim().len() { cut + "…" } else { cut }
}

fn pattern(text: &str) -> Result<regex::Regex, String> {
    regex::Regex::new(text).map_err(|_| format!("'{}' is not a valid pattern", text))
}

fn number(text: &str) -> Result<f64, String> {
    let number = text.trim().parse::<f64>().ok().filter(|n| n.is_finite());
    number.ok_or_else(|| format!("\"{}\" is not a number", short(text)))
}

/// Without regard for capitals and for the spaces around: an AI answers "Yes" or "yes\n".
fn holds(test: &str, value: &str, with: &str) -> Result<bool, String> {
    if test == "matches" {
        return Ok(pattern(with)?.is_match(value));
    }
    if matches!(test, "more" | "less" | "at_least" | "at_most") {
        let (value, with) = (number(value)?, number(with)?);
        return Ok(match test {
            "more" => value > with,
            "less" => value < with,
            "at_least" => value >= with,
            _ => value <= with,
        });
    }
    let (value, with) = (value.trim().to_lowercase(), with.trim().to_lowercase());
    Ok(match test {
        "is" => value == with,
        "is_not" => value != with,
        "contains" => value.contains(&with),
        "contains_not" => !value.contains(&with),
        "starts_with" => value.starts_with(&with),
        "ends_with" => value.ends_with(&with),
        "empty" => value.is_empty(),
        "not_empty" => !value.is_empty(),
        other => return Err(format!("unknown test '{}'", other)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn decide(rules: Value) -> Result<bool, String> {
        Rules::read(Some(&rules))?.decide(|text| Ok(text.to_string()), drop)
    }
    fn one(value: &str, test: &str, with: &str) -> Result<bool, String> {
        decide(json!({ "rules": [{ "value": value, "test": test, "with": with }] }))
    }

    #[test]
    fn every_test_can_say_yes_and_no() {
        let cases = [
            ("is", " Yes\n", "yes", "yes sir"), ("is_not", "a", "b", "A"), ("contains", "Bug: crash", "bug", "idea"),
            ("contains_not", "abc", "z", "B"), ("starts_with", "OK, done", "ok", "done"), ("ends_with", "OK, done\n", "DONE", "ok"),
            ("more", "10", "9", "10"), ("less", "9.5", "10", "9.5"), ("at_least", "10", "10", "11"), ("at_most", "-1", "-1", "-2"),
            ("matches", "v1.20", r"^v\d+\.\d+$", "^V"),
        ];
        for (test, value, yes, no) in cases {
            assert_eq!((one(value, test, yes), one(value, test, no)), (Ok(true), Ok(false)), "{test}");
        }
        // What is looked at was there when it was written, and gave nothing
        let empty = |result: &str| {
            let rules = Rules::read(Some(&json!({ "rules": [{ "value": "{output.a}", "test": "empty" }] }))).unwrap();
            rules.decide(|text| Ok(text.replace("{output.a}", result)), drop)
        };
        assert_eq!((empty(" \n"), empty("a")), (Ok(true), Ok(false)));
        assert_eq!((one("a", "not_empty", ""), empty("").map(|e| !e)), (Ok(true), Ok(false)));
        assert_eq!(TESTS.len(), cases.len() + 2);
    }

    #[test]
    fn all_the_rules_or_any_of_them() {
        let two = |any, a, b| {
            let rule = |n: u32| json!({ "value": n, "test": "is", "with": 1 });
            decide(json!({ "any": any, "rules": [rule(a), rule(b)] })).unwrap()
        };
        assert_eq!([two(false, 1, 1), two(false, 1, 2), two(true, 1, 2), two(true, 2, 1), two(true, 2, 2)], [true, false, true, true, false]);
    }

    #[test]
    fn what_cannot_be_decided_is_an_error_and_not_a_no() {
        assert_eq!(one("many", "more", "3").unwrap_err(), "\"many\" is not a number");
        assert!(one("a", "matches", "(").unwrap_err().contains("not a valid pattern"));
        assert!(one("a", "resembles", "b").unwrap_err().contains("unknown test"));
        assert!(one("", "is", "b").unwrap_err().contains("no value"));
        assert!(decide(json!({})).unwrap_err().contains("no condition"));
        assert!(decide(json!({ "rules": "x" })).unwrap_err().contains("cannot be read"));
    }
}
