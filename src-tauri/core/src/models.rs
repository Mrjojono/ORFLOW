//! What the models of the Claude API are called, and cost.

use crate::process::{Tokens, Used};

pub const USUAL: &str = "claude-opus-5-6";

/// Dollars for a million tokens, read and written. From
/// https://platform.claude.com/docs/en/about-claude/pricing (December 2026).
const PRICES: &[(&str, f64, f64)] = &[
    ("claude-fable-5-2", 8.0, 40.0),
    ("claude-fable-5-1", 10.0, 50.0),
    ("claude-fable-5", 10.0, 50.0),
    ("claude-opus-5-6", 4.0, 20.0),
    ("claude-opus-5-5", 4.0, 20.0),
    ("claude-opus-5", 5.0, 25.0),
    ("claude-opus-4-8", 5.0, 25.0),
    ("claude-opus-4-7", 5.0, 25.0),
    ("claude-opus-4-6", 5.0, 25.0),
    ("claude-sonnet-5-6", 2.0, 10.0),
    ("claude-sonnet-5-5", 2.0, 10.0),
    ("claude-sonnet-5", 2.0, 10.0),
    ("claude-sonnet-4-6", 3.0, 15.0),
    ("claude-haiku-5-5", 0.1, 0.5),
    ("claude-haiku-4-5", 1.0, 5.0),
];

/// The short names that Claude Code understands, for the API which does not.
pub fn full_name(name: &str) -> &str {
    match name {
        "" | "opus" => USUAL,
        "sonnet" => "claude-sonnet-5-6",
        "haiku" => "claude-haiku-5-5",
        "fable" => "claude-fable-5-2",
        name => name,
    }
}

/// The name of a model without what does not change which one it is: a date, a size of context.
pub fn plain_name(name: &str) -> &str {
    let name = name.split('[').next().unwrap_or(name);
    match name.rsplit_once('-') {
        Some((start, date)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => start,
        _ => name,
    }
}

/// Share what a step cost and used between its models. What they do not explain is kept under
/// `usual`, the one that was asked, so that nothing is lost from the total.
pub fn share(cost: Option<f64>, tokens: Option<Tokens>, told: Vec<Used>, usual: &str) -> Vec<Used> {
    let mut all: Vec<Used> = Vec::new();
    for used in told {
        add(&mut all, Used { model: plain_name(&used.model).into(), ..used });
    }
    let usual = if all.len() == 1 { all[0].model.clone() } else { plain_name(usual).to_string() };
    let known: f64 = all.iter().filter_map(|u| u.cost_usd).sum();
    let rest = cost.map(|cost| cost - known).filter(|rest| *rest > 1e-9 || all.is_empty());
    let unseen = tokens.filter(|_| all.is_empty());
    if rest.is_some() || unseen.is_some() {
        add(&mut all, Used { model: usual, cost_usd: rest, tokens: unseen.unwrap_or_default() });
    }
    all
}

pub fn add(all: &mut Vec<Used>, used: Used) {
    match all.iter_mut().find(|u| u.model == used.model) {
        Some(same) => {
            same.cost_usd = same.cost_usd.zip(used.cost_usd).map(|(a, b)| a + b).or(same.cost_usd).or(used.cost_usd);
            same.tokens += used.tokens;
        }
        None => all.push(used),
    }
}

/// None: this model is not in the list, its price is not known.
pub fn cost(model: &str, tokens: Tokens) -> Option<f64> {
    // Some names end with a date
    let is_it = |name: &str| model.strip_prefix(name).is_some_and(|end| end.is_empty() || (end.len() == 9 && end.starts_with('-')));
    let (name, mut input, mut output) = *PRICES.iter().find(|(name, ..)| is_it(name))?;
    if name == "claude-haiku-5-5" && tokens.input > 100_000 {
        (input, output) = (input * 5.0, output * 5.0);
    }
    Some((tokens.input as f64 * input + tokens.output as f64 * output) / 1_000_000.0)
}

/// Can the API give a request that this model declined to another one?
pub fn has_fallback(model: &str) -> bool {
    ["claude-fable-5", "claude-opus-5", "claude-sonnet-5-5", "claude-sonnet-5-6"].iter().any(|name| model.starts_with(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cost_follows_the_model() {
        let million = Tokens { input: 1_000_000, output: 1_000_000 };
        assert_eq!(cost("claude-opus-5-6", million), Some(24.0));
        assert_eq!(cost("claude-opus-5", million), Some(30.0));
        assert_eq!(cost("claude-haiku-4-5-20251001", million), Some(6.0));
        assert_eq!(cost("claude-haiku-5-5", million), Some(3.0));
        assert_eq!(cost("claude-haiku-5-5", Tokens { input: 100_000, output: 0 }), Some(0.01));
        assert_eq!(cost("another-model", million), None);
    }

    #[test]
    fn nothing_is_lost_when_models_share_a_cost() {
        let used = |model: &str, cost_usd, input| Used { model: model.into(), cost_usd, tokens: Tokens { input, output: 1 } };
        let tokens = Some(Tokens { input: 9, output: 1 });
        // As told, with their plain names
        let told = vec![used("claude-opus-5-6[1m]", Some(0.3), 5), used("claude-haiku-4-5-20251001", Some(0.1), 4)];
        assert_eq!(share(Some(0.4), tokens, told, "opus"), [used("claude-opus-5-6", Some(0.3), 5), used("claude-haiku-4-5", Some(0.1), 4)]);
        // One model, whose cost is only in the total
        assert_eq!(share(Some(0.4), tokens, vec![used("a", None, 5)], "opus"), [used("a", Some(0.4), 5)]);
        // Nothing told
        assert_eq!(share(Some(0.4), tokens, vec![], "opus"), [used("opus", Some(0.4), 9)]);
        // Stopped: what it read is known, not what it cost
        assert_eq!(share(None, tokens, vec![], ""), [used("", None, 9)]);
        assert_eq!(share(None, None, vec![], "opus"), []);
        let costs: f64 = share(Some(1.0), tokens, vec![used("a", Some(0.3), 1), used("b", None, 1)], "c").iter().filter_map(|u| u.cost_usd).sum();
        assert!((costs - 1.0).abs() < 1e-9);
    }

    #[test]
    fn short_names_are_completed() {
        assert_eq!(["", "opus", "claude-x"].map(full_name), [USUAL, USUAL, "claude-x"]);
        assert!(has_fallback(USUAL) && !has_fallback("claude-haiku-5-5") && !has_fallback("claude-sonnet-5"));
    }
}
