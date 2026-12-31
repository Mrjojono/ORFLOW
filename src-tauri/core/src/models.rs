//! What the models of the Claude API are called, and cost.

use crate::process::Tokens;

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
    fn short_names_are_completed() {
        assert_eq!(["", "opus", "claude-x"].map(full_name), [USUAL, USUAL, "claude-x"]);
        assert!(has_fallback(USUAL) && !has_fallback("claude-haiku-5-5") && !has_fallback("claude-sonnet-5"));
    }
}
