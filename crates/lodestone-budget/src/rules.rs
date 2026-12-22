//! What a used part of a limit means. Pure.

use lodestone_domain::BudgetRules;
use serde::Serialize;

/// How close to a limit the use is. Later ones are stricter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Nothing changes.
    Open,
    /// The user is warned, and new runs use a cheaper model.
    Warn,
    /// Nothing new starts.
    Pause,
    /// What runs is stopped.
    Stop,
}

/// How much of a limit is used, in whole percent, rounded down: 89.9 % is not 90 % yet.
pub fn percent(used: i64, limit: i64) -> i64 {
    let percent = i128::from(used.max(0)) * 100 / i128::from(limit.max(1));
    i64::try_from(percent).unwrap_or(i64::MAX)
}

/// What it means that `used` tokens of `limit` are used.
pub fn level(used: i64, limit: i64, rules: &BudgetRules) -> Level {
    let percent = percent(used, limit);
    let reached = |threshold: u8| percent >= i64::from(threshold);
    if reached(rules.stop_pct) {
        Level::Stop
    } else if reached(rules.pause_pct) {
        Level::Pause
    } else if reached(rules.warn_pct) {
        Level::Warn
    } else {
        Level::Open
    }
}

/// Whether a task used so much more than planned that the user should know: 150 % of its estimate.
/// One without an estimate never did.
pub fn is_over_estimate(used: i64, estimate: i64) -> bool {
    estimate > 0 && percent(used, estimate) >= 150
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_threshold_begins_exactly_there() {
        let rules = BudgetRules::default();
        // A limit of 2,000,000: one token less is still the level before.
        let cases = [
            (0, Level::Open),
            (1_399_999, Level::Open),
            (1_400_000, Level::Warn),
            (1_799_999, Level::Warn),
            (1_800_000, Level::Pause),
            (1_999_999, Level::Pause),
            (2_000_000, Level::Stop),
            (9_000_000, Level::Stop),
        ];
        for (used, expected) in cases {
            assert_eq!(level(used, 2_000_000, &rules), expected, "{used}");
        }
        // A limit that 100 does not divide.
        assert_eq!(level(6, 7, &rules), Level::Warn); // 85.7 %
        assert_eq!(level(4, 7, &rules), Level::Open); // 57.1 %
    }

    #[test]
    fn other_thresholds_count_as_they_are() {
        let rules = BudgetRules {
            warn_pct: 50,
            pause_pct: 50,
            stop_pct: 80,
            step_down: true,
        };
        assert_eq!(level(49, 100, &rules), Level::Open);
        assert_eq!(level(50, 100, &rules), Level::Pause);
        assert_eq!(level(80, 100, &rules), Level::Stop);
    }

    #[test]
    fn numbers_at_the_edge_do_not_overflow() {
        let rules = BudgetRules::default();
        assert_eq!(level(i64::MAX, 1, &rules), Level::Stop);
        assert_eq!(percent(i64::MAX, i64::MAX), 100);
        assert_eq!(percent(-5, 10), 0);
        assert_eq!(level(0, 0, &rules), Level::Open);
    }

    #[test]
    fn a_task_is_over_its_estimate_from_half_as_much_again() {
        assert!(!is_over_estimate(149_999, 100_000));
        assert!(is_over_estimate(150_000, 100_000));
        assert!(!is_over_estimate(1_000_000, 0));
    }
}
