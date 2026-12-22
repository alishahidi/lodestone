//! How long a text is for a model, roughly.

/// About how many tokens a text has: one for four characters. Only the model's own counter knows it
/// exactly, and that would need the network. Code has a little more, prose a little less.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

#[cfg(test)]
mod tests {
    use super::estimate_tokens;

    #[test]
    fn letters_count_and_not_bytes() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("ééééé"), 2);
    }
}
