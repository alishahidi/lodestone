//! Live usage tracking and the loop detector.

use std::collections::{BTreeMap, HashMap, HashSet};

use lodestone_domain::Usage;

use crate::stream::{MessageUsage, ResultEvent};

/// Sums usage across a run's assistant messages.
///
/// One message is often split over several stream lines that repeat its
/// usage, so usage is kept per message id (latest value wins) and summed.
/// Live output counts run low while a message streams; the final `result`
/// event replaces the totals with the authoritative numbers.
#[derive(Debug, Default, Clone)]
pub struct UsageTracker {
    per_message: HashMap<String, MessageUsage>,
    /// The messages of the rounds before.
    counted: HashSet<String>,
    final_usage: Option<Usage>,
    /// The rounds before this one. A message in the last moment starts another round.
    before: Usage,
    /// The model of each message.
    models: HashMap<String, String>,
    /// What the session had cost before this run.
    cost_before: f64,
}

impl UsageTracker {
    /// A tracker for a session that has cost this much already.
    pub fn going_on(cost_before: f64) -> Self {
        Self {
            cost_before,
            ..Self::default()
        }
    }

    /// Another round begins after a result.
    pub fn next_round(&mut self) {
        if self.final_usage.is_some() {
            self.before = self.total();
            self.final_usage = None;
            self.counted.extend(self.per_message.keys().cloned());
        }
    }

    /// Records the latest usage of one message. Returns true when the total changed.
    pub fn record_message(&mut self, message_id: &str, usage: MessageUsage) -> bool {
        if self.final_usage.is_some() {
            return false;
        }
        let prev = self.per_message.insert(message_id.to_owned(), usage);
        prev != Some(usage)
    }

    /// Records which model wrote a message. Claude Code's own messages have a name such as
    /// `<synthetic>`, and no model.
    pub fn record_model(&mut self, message_id: &str, model: &str) {
        if !model.starts_with('<') {
            self.models.insert(message_id.to_owned(), model.to_owned());
        }
    }

    /// The model that answered. With several, the one that read and wrote the most.
    pub fn model(&self) -> Option<&str> {
        let mut tokens: BTreeMap<&str, i64> = BTreeMap::new();
        for (id, model) in &self.models {
            let used = self.per_message.get(id).copied().unwrap_or_default();
            *tokens.entry(model).or_default() += used.input_tokens
                + used.output_tokens
                + used.cache_read_tokens
                + used.cache_write_tokens;
        }
        tokens.into_iter().max_by_key(|(_, n)| *n).map(|(m, _)| m)
    }

    /// Applies the final result's usage and cost. A result without usage keeps the live totals.
    pub fn record_result(&mut self, result: &ResultEvent) {
        // Of all rounds, and of what the session did before this run.
        let cost = result.total_cost_usd;
        let cost = cost.map(|all| (all - self.cost_before).max(0.0));
        if result.usage == MessageUsage::default() {
            let live = self.total();
            self.final_usage = Some(Usage {
                cost_usd: cost.unwrap_or(live.cost_usd),
                ..live
            });
            return;
        }
        let u = result.usage;
        let before = self.before;
        self.final_usage = Some(Usage {
            input_tokens: before.input_tokens + u.input_tokens,
            output_tokens: before.output_tokens + u.output_tokens,
            cache_read_tokens: before.cache_read_tokens + u.cache_read_tokens,
            cache_write_tokens: before.cache_write_tokens + u.cache_write_tokens,
            cost_usd: cost.unwrap_or(before.cost_usd),
        });
    }

    /// Current totals.
    pub fn total(&self) -> Usage {
        if let Some(u) = self.final_usage {
            return u;
        }
        let now = self.per_message.iter();
        now.filter(|(id, _)| !self.counted.contains(*id))
            .fold(self.before, |mut acc, (_, m)| {
                acc.input_tokens += m.input_tokens;
                acc.output_tokens += m.output_tokens;
                acc.cache_read_tokens += m.cache_read_tokens;
                acc.cache_write_tokens += m.cache_write_tokens;
                acc
            })
    }
}

/// Detects a run stuck repeating the same tool error.
#[derive(Debug, Clone)]
pub struct LoopDetector {
    threshold: u32,
    counts: HashMap<String, u32>,
}

impl LoopDetector {
    /// A detector that trips when one normalized error is seen `threshold` times.
    pub fn new(threshold: u32) -> Self {
        Self {
            threshold: threshold.max(1),
            counts: HashMap::new(),
        }
    }

    /// Records a tool error. Returns true when the threshold is reached.
    pub fn record_error(&mut self, tool_name: &str, content: &str) -> bool {
        let key = format!("{tool_name}:{}", normalize_error(content));
        let n = self.counts.entry(key).or_insert(0);
        *n += 1;
        *n >= self.threshold
    }
}

/// Normalizes an error message so cosmetic differences (numbers, line and
/// column positions, timings, whitespace, case) don't hide a repeat.
pub fn normalize_error(content: &str) -> String {
    let mut out = String::with_capacity(content.len().min(300));
    let mut last_was_digit = false;
    let mut last_was_space = false;
    for c in content.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_digit() {
            if !last_was_digit {
                out.push('#');
            }
            last_was_digit = true;
            last_was_space = false;
            continue;
        }
        if c == '.' && last_was_digit {
            // "0.31" → "#": the decimal point belongs to the number.
            continue;
        }
        last_was_digit = false;
        if c.is_whitespace() {
            if !last_was_space && !out.is_empty() {
                out.push(' ');
            }
            last_was_space = true;
            continue;
        }
        last_was_space = false;
        out.push(c);
        if out.len() >= 300 {
            break;
        }
    }
    out.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_the_one_that_did_the_most() {
        let mut t = UsageTracker::default();
        assert_eq!(t.model(), None);
        for (id, model, tokens) in [
            ("a", "claude-haiku-5-5", 10),
            ("b", "claude-sonnet-5-5", 8),
            ("c", "claude-sonnet-5-5", 8),
            ("d", "<synthetic>", 90),
        ] {
            t.record_model(id, model);
            t.record_message(id, mu(tokens, 0));
        }
        assert_eq!(t.model(), Some("claude-sonnet-5-5"));
    }

    fn mu(i: i64, o: i64) -> MessageUsage {
        MessageUsage {
            input_tokens: i,
            output_tokens: o,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        }
    }

    #[test]
    fn repeated_message_counts_once() {
        let mut t = UsageTracker::default();
        assert!(t.record_message("m1", mu(2, 21)));
        assert!(!t.record_message("m1", mu(2, 21)));
        assert!(t.record_message("m2", mu(2, 1)));
        assert_eq!(t.total().input_tokens, 4);
        assert_eq!(t.total().output_tokens, 22);
    }

    #[test]
    fn result_overrides_live_totals() {
        let mut t = UsageTracker::default();
        t.record_message("m1", mu(2, 21));
        t.record_result(&ResultEvent {
            subtype: "success".into(),
            is_error: false,
            result: None,
            structured_output: None,
            errors: vec![],
            num_turns: Some(1),
            session_id: None,
            usage: mu(4, 164),
            total_cost_usd: Some(0.002),
        });
        assert_eq!(t.total().output_tokens, 164);
        assert!((t.total().cost_usd - 0.002).abs() < 1e-12);
        assert!(!t.record_message("m3", mu(9, 9)));
    }

    #[test]
    fn normalization_hides_numbers_and_spacing() {
        assert_eq!(
            normalize_error("Error: test failed at src/lib.rs:12:5 (took 0.31s)"),
            normalize_error("error:  test failed at src/lib.rs:14:9 (took 0.27s)\n")
        );
        assert_ne!(
            normalize_error("file not found"),
            normalize_error("permission denied")
        );
    }

    #[test]
    fn loop_trips_on_third_repeat() {
        let mut d = LoopDetector::new(3);
        assert!(!d.record_error("Bash", "boom 1"));
        assert!(!d.record_error("Bash", "other"));
        assert!(!d.record_error("Bash", "boom 2"));
        assert!(d.record_error("Bash", "boom 3"));
    }

    #[test]
    fn same_error_from_different_tools_is_separate() {
        let mut d = LoopDetector::new(2);
        assert!(!d.record_error("Read", "nope"));
        assert!(!d.record_error("Bash", "nope"));
    }
}
