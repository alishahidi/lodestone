//! The critical path: the chain of unfinished tasks that decides how much is left before a project can be over.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::entities::{Id, Milestone, Task};

/// Tasks that can only be done one after the other, and need the most tokens of all such chains.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CriticalPath {
    /// The tasks in the order in which they can be done. Empty when nothing is left.
    pub tasks: Vec<Id>,
    /// What they still need together, by their estimates.
    pub tokens: i64,
}

/// The longest chain that ends with a task: its tokens, its number of tasks, and the task before.
#[derive(Clone, Copy)]
struct Chain<'a> {
    tokens: i64,
    tasks: usize,
    before: Option<&'a str>,
}

/// What waits for what among the unfinished tasks.
struct Waiting<'a> {
    open: Vec<&'a Task>,
    /// For each task everything it needs, also through others.
    needs: HashMap<&'a str, HashSet<&'a str>>,
    /// The plan of each milestone, and its place there.
    places: HashMap<&'a str, (&'a str, i64)>,
}

impl<'a> Waiting<'a> {
    fn new(tasks: &'a [Task], milestones: &'a [Milestone]) -> Self {
        let direct: HashMap<&str, &Vec<Id>> = tasks
            .iter()
            .map(|t| (t.id.as_str(), &t.depends_on))
            .collect();
        let all_of = |task: &'a Task| {
            let mut seen: HashSet<&str> = HashSet::new();
            let mut next: Vec<&str> = task.depends_on.iter().map(String::as_str).collect();
            while let Some(id) = next.pop() {
                if seen.insert(id) {
                    let more = direct.get(id).into_iter().flat_map(|d| d.iter());
                    next.extend(more.map(String::as_str));
                }
            }
            seen
        };
        let place = |m: &'a Milestone| (m.id.as_str(), (m.branch.as_str(), m.order));
        Self {
            open: tasks.iter().filter(|t| !t.status.is_terminal()).collect(),
            needs: tasks.iter().map(|t| (t.id.as_str(), all_of(t))).collect(),
            places: milestones.iter().map(place).collect(),
        }
    }

    fn place(&self, task: &Task) -> Option<(&'a str, i64)> {
        self.places.get(task.milestone_id.as_deref()?).copied()
    }

    /// The same rule as in [`crate::readiness`]: a task waits for what it depends on, and for the earlier milestones
    /// of its plan, unless something there needs the task itself.
    fn waits_for(&self, task: &Task, other: &Task) -> bool {
        if task.depends_on.contains(&other.id) {
            return true;
        }
        let is_earlier = match (self.place(task), self.place(other)) {
            (Some((plan, own)), Some((its_plan, its))) => plan == its_plan && its < own,
            _ => false,
        };
        let needs = self.needs.get(other.id.as_str());
        is_earlier && !needs.is_some_and(|n| n.contains(task.id.as_str()))
    }

    /// Fills `found` with the longest chain that ends with `task`. One that waits for itself in a circle is not
    /// followed around.
    fn chain(
        &self,
        task: &'a Task,
        left: &impl Fn(&Task) -> i64,
        found: &mut HashMap<&'a str, Option<Chain<'a>>>,
    ) -> Option<Chain<'a>> {
        if let Some(known) = found.get(task.id.as_str()) {
            return *known;
        }
        found.insert(&task.id, None);
        let mut best: Option<(Chain, &str)> = None;
        for other in &self.open {
            if other.id == task.id || !self.waits_for(task, other) {
                continue;
            }
            let Some(chain) = self.chain(other, left, found) else {
                continue;
            };
            if best.is_none_or(|(b, _)| (chain.tokens, chain.tasks) > (b.tokens, b.tasks)) {
                best = Some((chain, &other.id));
            }
        }
        let (tokens, tasks) = best.map_or((0, 0), |(b, _)| (b.tokens, b.tasks));
        let own = Chain {
            tokens: tokens.saturating_add(left(task).max(0)),
            tasks: tasks + 1,
            before: best.map(|(_, id)| id),
        };
        found.insert(&task.id, Some(own));
        Some(own)
    }
}

/// Finds the critical path. `left` says how many tokens an unfinished task still needs. Of two chains that need the
/// same, the one with more tasks counts.
pub fn critical_path(
    tasks: &[Task],
    milestones: &[Milestone],
    left: impl Fn(&Task) -> i64,
) -> CriticalPath {
    let waiting = Waiting::new(tasks, milestones);
    let mut found = HashMap::new();
    let mut longest: Option<(Chain, &str)> = None;
    for task in &waiting.open {
        let Some(chain) = waiting.chain(task, &left, &mut found) else {
            continue;
        };
        if longest.is_none_or(|(l, _)| (chain.tokens, chain.tasks) > (l.tokens, l.tasks)) {
            longest = Some((chain, &task.id));
        }
    }
    let Some((Chain { tokens, .. }, last)) = longest else {
        return CriticalPath::default();
    };
    let mut path = vec![last.to_owned()];
    let before = |id: &str| found.get(id).copied().flatten().and_then(|c| c.before);
    let mut at = last;
    while let Some(id) = before(at) {
        path.push(id.to_owned());
        at = id;
    }
    path.reverse();
    CriticalPath {
        tasks: path,
        tokens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::TaskStatus::{self, *};
    use crate::readiness::tests::{milestone, task as any_task};

    fn task(id: &str, ms: Option<&str>, status: TaskStatus, tokens: i64, deps: &[&str]) -> Task {
        Task {
            token_estimate: tokens,
            ..any_task(id, ms, 0, status, deps)
        }
    }

    fn path(tasks: &[Task], milestones: &[Milestone]) -> (Vec<String>, i64) {
        let found = critical_path(tasks, milestones, |t| t.token_estimate);
        (found.tasks, found.tokens)
    }

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn the_chain_that_needs_most_counts_and_not_the_one_with_most_tasks() {
        let tasks = [
            task("a", None, Todo, 10, &[]),
            task("b", None, Todo, 10, &["a"]),
            task("c", None, Todo, 10, &["b"]),
            task("big", None, Todo, 50, &["a"]),
            task("end", None, Todo, 1, &["big", "c"]),
        ];
        assert_eq!(path(&tasks, &[]), (ids(&["a", "big", "end"]), 61));
    }

    #[test]
    fn what_is_over_is_not_on_it() {
        let tasks = [
            task("a", None, Done, 900, &[]),
            task("b", None, NeedsHuman, 10, &["a"]),
            task("c", None, Skipped, 900, &["b"]),
            task("d", None, Todo, 10, &["b", "c"]),
        ];
        assert_eq!(path(&tasks, &[]), (ids(&["b", "d"]), 20));
        assert_eq!(path(&tasks[..1], &[]), (vec![], 0));
        assert_eq!(path(&[], &[]), (vec![], 0));
    }

    #[test]
    fn a_milestone_waits_for_the_one_before_it() {
        let mut milestones = [milestone("m1", 1), milestone("m2", 2)];
        let tasks = [
            task("a", Some("m1"), Todo, 10, &[]),
            task("slow", Some("m1"), Todo, 70, &[]),
            task("b", Some("m2"), Todo, 20, &["a"]),
        ];
        assert_eq!(path(&tasks, &milestones), (ids(&["slow", "b"]), 90));
        // Plans do not wait for each other.
        milestones[1].branch = "lodestone/other".into();
        assert_eq!(path(&tasks, &milestones), (ids(&["slow"]), 70));
    }

    #[test]
    fn without_estimates_the_longest_chain_counts() {
        let tasks = [
            task("alone", None, Todo, 0, &[]),
            task("a", None, Todo, 0, &[]),
            task("b", None, Todo, -5, &["a"]),
        ];
        assert_eq!(path(&tasks, &[]), (ids(&["a", "b"]), 0));
    }

    #[test]
    fn a_circle_or_a_missing_task_ends_too() {
        let milestones = [milestone("m1", 1), milestone("m2", 2)];
        let tasks = [
            task("a", Some("m1"), Todo, 10, &["c", "gone"]),
            task("b", Some("m1"), Todo, 10, &["d"]),
            task("c", Some("m2"), Todo, 10, &[]),
            task("d", Some("m2"), Todo, 10, &["d"]),
        ];
        let (found, _) = path(&tasks, &milestones);
        let once: HashSet<_> = found.iter().collect();
        assert!(!found.is_empty() && once.len() == found.len(), "{found:?}");
    }

    #[test]
    fn a_long_plan_is_quick() {
        let milestones: Vec<_> = (0..20).map(|i| milestone(&format!("m{i}"), i)).collect();
        let tasks: Vec<_> = (0..1000)
            .map(|i| {
                let before = format!("t{}", i - 1);
                let deps: &[&str] = if i % 50 == 0 { &[] } else { &[&before] };
                let own = format!("m{}", i / 50);
                task(&format!("t{i}"), Some(&own), Todo, 1, deps)
            })
            .collect();
        let began = std::time::Instant::now();
        assert_eq!(path(&tasks, &milestones).1, 1000);
        assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
    }
}
