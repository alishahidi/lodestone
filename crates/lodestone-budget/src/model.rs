//! Which model is cheaper than another.

use lodestone_domain::MODEL_LADDER;

/// The short name of a model: `opus` for `claude-opus-5-6` or `opus[1m]`. One that is not known
/// keeps its name.
pub fn family(model: &str) -> &str {
    let known = MODEL_LADDER.iter().find(|name| model.contains(**name));
    known.copied().unwrap_or(model)
}

/// The next cheaper model. `None` for the cheapest one, and for one that is not known.
pub fn cheaper(model: &str) -> Option<&'static str> {
    let at = MODEL_LADDER
        .iter()
        .position(|name| *name == family(model))?;
    at.checked_sub(1).map(|below| MODEL_LADDER[below])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_step_down_and_never_below_the_cheapest() {
        assert_eq!(cheaper("fable"), Some("opus"));
        assert_eq!(cheaper("opus"), Some("sonnet"));
        assert_eq!(cheaper("claude-opus-5-6"), Some("sonnet"));
        assert_eq!(cheaper("opus[1m]"), Some("sonnet"));
        assert_eq!(cheaper("sonnet"), Some("haiku"));
        assert_eq!(cheaper("haiku"), None);
        assert_eq!(cheaper("acme-large"), None);
    }

    #[test]
    fn a_family_is_the_short_name() {
        assert_eq!(family("claude-haiku-5-5"), "haiku");
        assert_eq!(family("acme-large"), "acme-large");
    }
}
