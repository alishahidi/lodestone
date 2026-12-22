//! Tokens per day, split by model or by project. Pure.

use lodestone_store::SpentRun;
use serde::Serialize;

use crate::model::family;

/// The models that have a colour of their own, in the order they are drawn.
const MODELS: [&str; 3] = ["sonnet", "opus", "haiku"];
/// How many projects have a colour of their own.
const NAMED_PROJECTS: usize = 3;
const OTHER: &str = "other";

/// Tokens of some days, split into a few parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UsageChart {
    /// What each part of a day is.
    pub series: Vec<Series>,
    /// The days, oldest first.
    pub days: Vec<DayUse>,
}

/// One part of every day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Series {
    /// The model, the project, or "other".
    pub name: String,
    /// Its colour: 0 to 2. A model has the same one in every chart, whatever else was used.
    pub colour: u8,
    /// Everything that has no part of its own. It is the last one.
    pub rest: bool,
}

/// What was used on one day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DayUse {
    /// When it began, on the user's clock.
    pub at: i64,
    /// Tokens of each part, in the order of the parts.
    pub tokens: Vec<i64>,
}

/// Splits what runs used by day and by part. `part_of` gives the place of a run's part in `names`,
/// or `None` for the rest.
fn split(
    runs: &[SpentRun],
    days: &[i64],
    names: &[&str],
    part_of: impl Fn(&SpentRun) -> Option<usize>,
) -> UsageChart {
    let mut tokens = vec![vec![0; names.len() + 1]; days.len()];
    for run in runs {
        // The last day that began before the run did.
        let Some(day) = days.partition_point(|d| *d <= run.at).checked_sub(1) else {
            continue;
        };
        tokens[day][part_of(run).unwrap_or(names.len())] += run.tokens;
    }
    // Only what there is gets a name in the legend.
    let used: Vec<bool> = (0..=names.len())
        .map(|part| tokens.iter().any(|day| day[part] > 0))
        .collect();
    let kept = |part: &usize| used[*part];
    let series = (0..=names.len()).filter(kept).map(|part| Series {
        name: names.get(part).copied().unwrap_or(OTHER).to_owned(),
        colour: u8::try_from(part).unwrap_or(u8::MAX),
        rest: part == names.len(),
    });
    let day = |(at, day): (&i64, &Vec<i64>)| DayUse {
        at: *at,
        tokens: (0..=names.len()).filter(kept).map(|p| day[p]).collect(),
    };
    UsageChart {
        series: series.collect(),
        days: days.iter().zip(&tokens).map(day).collect(),
    }
}

/// Tokens per day by model.
pub(crate) fn by_model(runs: &[SpentRun], days: &[i64]) -> UsageChart {
    split(runs, days, &MODELS, |run| {
        MODELS.iter().position(|name| *name == family(&run.model))
    })
}

/// Tokens per day by project: the three that used the most, and the rest together. `projects` has
/// the id and the name of each. They keep its order, so a colour does not move with every run.
pub(crate) fn by_project(
    runs: &[SpentRun],
    days: &[i64],
    projects: &[(String, String)],
) -> UsageChart {
    let since = days.first().copied().unwrap_or(i64::MAX);
    let is_of = |run: &SpentRun, id: &str| run.project_id.as_deref() == Some(id);
    let used = |id: &str| -> i64 {
        let own = runs.iter().filter(|r| r.at >= since && is_of(r, id));
        own.map(|r| r.tokens).sum()
    };
    let mut most: Vec<_> = projects
        .iter()
        .enumerate()
        .map(|(place, (id, _))| (used(id), place))
        .collect();
    most.sort_by_key(|(tokens, place)| (-tokens, *place));
    most.truncate(NAMED_PROJECTS);
    most.sort_by_key(|(_, place)| *place);
    let named: Vec<_> = most.iter().map(|(_, place)| &projects[*place]).collect();
    let names: Vec<&str> = named.iter().map(|(_, name)| name.as_str()).collect();
    split(runs, days, &names, |run| {
        named.iter().position(|(id, _)| is_of(run, id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(at: i64, project: Option<&str>, model: &str, tokens: i64) -> SpentRun {
        SpentRun {
            at,
            project_id: project.map(Into::into),
            model: model.into(),
            tokens,
            cache_read_tokens: 0,
            cache_read_counted: 0,
            cost_usd: 0.0,
        }
    }

    fn names(chart: &UsageChart) -> Vec<&str> {
        chart.series.iter().map(|s| s.name.as_str()).collect()
    }

    fn tokens(chart: &UsageChart) -> Vec<Vec<i64>> {
        chart.days.iter().map(|d| d.tokens.clone()).collect()
    }

    #[test]
    fn a_run_counts_for_the_day_it_started() {
        let runs = [
            run(99, None, "sonnet", 1000),
            run(100, None, "sonnet", 1),
            run(199, None, "claude-sonnet-5-6", 2),
            run(200, None, "haiku", 4),
            run(999, None, "haiku", 8),
        ];
        let chart = by_model(&runs, &[100, 200, 300]);
        assert_eq!(names(&chart), ["sonnet", "haiku"]);
        assert_eq!(tokens(&chart), [[3, 0], [0, 4], [0, 8]]);
        assert_eq!(chart.days[1].at, 200);
        // Without opus, haiku still has its own colour.
        let colours: Vec<u8> = chart.series.iter().map(|s| s.colour).collect();
        assert_eq!(colours, [0, 2]);
    }

    #[test]
    fn models_keep_their_place_and_the_rest_is_last() {
        let runs = [
            run(1, None, "fable", 5),
            run(1, None, "acme-large", 6),
            run(1, None, "opus", 7),
            run(1, None, "sonnet", 8),
        ];
        let chart = by_model(&runs, &[0]);
        assert_eq!(names(&chart), ["sonnet", "opus", "other"]);
        assert_eq!(tokens(&chart), [[8, 7, 11]]);
        let rest: Vec<bool> = chart.series.iter().map(|s| s.rest).collect();
        assert_eq!(rest, [false, false, true]);
    }

    #[test]
    fn the_projects_that_used_the_most_have_a_name() {
        // The last one is itself called "other".
        let projects = ["api", "docs", "web", "infra", "other"].map(|n| (n.into(), n.into()));
        let runs = [
            run(-1, Some("docs"), "haiku", 900), // before the first day
            run(1, Some("docs"), "haiku", 1),
            run(1, Some("web"), "haiku", 30),
            run(1, Some("other"), "haiku", 40),
            run(1, Some("api"), "haiku", 20),
            run(1, None, "haiku", 3), // of a deleted project
        ];
        let chart = by_project(&runs, &[0], &projects);
        assert_eq!(names(&chart), ["api", "web", "other", "other"]);
        assert_eq!(tokens(&chart), [[20, 30, 40, 4]]);
        assert!(chart.series[3].rest && !chart.series[2].rest);
    }

    #[test]
    fn days_without_runs_are_there() {
        let chart = by_project(&[], &[1, 2], &[]);
        assert_eq!((chart.series.len(), chart.days.len()), (0, 2));
    }
}
