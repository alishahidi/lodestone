//! The order of the parts of a change set, from the links between the projects.

use std::collections::{HashMap, HashSet};

use crate::entities::Id;

/// Where a part stands among the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The project of the part.
    pub project_id: Id,
    /// The projects whose parts must be done first.
    pub waits_for: Vec<Id>,
    /// Whether it depends on a part that also depends on it.
    pub in_circle: bool,
}

/// Puts the projects that change in the order they run. A project waits for those that give it something. `links` are
/// all links of the workspace, each from the project that gives to the one that uses. A project that stays as it is
/// passes on what it gets, so the parts on both sides of it still wait for each other.
///
/// Projects that depend on each other in a circle cannot all go first. They run one after the other, as they stand in
/// `projects`, and never at the same time. Otherwise the place in `projects` counts only where the links leave a choice.
pub fn order(projects: &[Id], links: &[(Id, Id)]) -> Vec<Place> {
    let uses = users(links);
    // Which parts each part gives something to.
    let gives: Vec<HashSet<usize>> = (0..projects.len())
        .map(|at| next_parts(at, projects, &uses))
        .collect();
    let reaches: Vec<HashSet<usize>> = (0..projects.len())
        .map(|at| all_after(at, &gives))
        .collect();
    let is_circle =
        |a: usize, b: usize| a != b && reaches[a].contains(&b) && reaches[b].contains(&a);
    let waits = |at: usize| -> Vec<usize> {
        let before_in_circle = (0..at).rev().find(|other| is_circle(*other, at));
        (0..projects.len())
            .filter(|other| match is_circle(*other, at) {
                true => Some(*other) == before_in_circle,
                false => *other != at && gives[*other].contains(&at),
            })
            .collect()
    };
    let waits: Vec<Vec<usize>> = (0..projects.len()).map(waits).collect();
    let place = |at: usize| Place {
        project_id: projects[at].clone(),
        waits_for: waits[at]
            .iter()
            .map(|other| projects[*other].clone())
            .collect(),
        in_circle: (0..projects.len()).any(|other| is_circle(other, at)),
    };
    in_turn(&waits).into_iter().map(place).collect()
}

/// Who uses what each project gives.
fn users(links: &[(Id, Id)]) -> HashMap<&str, Vec<&str>> {
    let mut uses: HashMap<&str, Vec<&str>> = HashMap::new();
    for (from, to) in links {
        uses.entry(from).or_default().push(to);
    }
    uses
}

/// The next parts after the one at `at`, also behind projects that have no part.
fn next_parts(at: usize, projects: &[Id], uses: &HashMap<&str, Vec<&str>>) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut open = vec![projects[at].as_str()];
    while let Some(project) = open.pop() {
        for next in uses.get(project).into_iter().flatten() {
            match projects.iter().position(|p| p == next) {
                Some(part) => {
                    found.insert(part);
                }
                None if seen.insert(next) => open.push(next),
                None => {}
            }
        }
    }
    found.remove(&at);
    found
}

/// Everything that comes after `at`, directly or through others.
fn all_after(at: usize, gives: &[HashSet<usize>]) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut open = vec![at];
    while let Some(part) = open.pop() {
        for next in &gives[part] {
            if found.insert(*next) {
                open.push(*next);
            }
        }
    }
    found
}

/// The places so that each stands behind those it waits for, and otherwise as they were.
fn in_turn(waits: &[Vec<usize>]) -> Vec<usize> {
    let mut placed: Vec<usize> = Vec::with_capacity(waits.len());
    let can_go = |at: usize, placed: &[usize]| {
        !placed.contains(&at) && waits[at].iter().all(|other| placed.contains(other))
    };
    while let Some(next) = (0..waits.len()).find(|at| can_go(*at, &placed)) {
        placed.push(next);
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &str) -> Vec<Id> {
        names.split_whitespace().map(Id::from).collect()
    }

    /// `lib>api` says that `lib` gives something to `api`. The answer is like `lib api<lib web<lib+api`, with a star for
    /// what is in a circle.
    fn ordered(projects: &str, links: &str) -> String {
        let link = |l: &str| {
            l.split_once('>')
                .map(|(a, b)| (a.into(), b.into()))
                .unwrap()
        };
        let links: Vec<(Id, Id)> = links.split_whitespace().map(link).collect();
        let places = order(&ids(projects), &links);
        let word = |p: &Place| {
            let star = if p.in_circle { "*" } else { "" };
            match p.waits_for.is_empty() {
                true => format!("{}{star}", p.project_id),
                false => format!("{}{star}<{}", p.project_id, p.waits_for.join("+")),
            }
        };
        places.iter().map(word).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn who_gives_goes_before_who_uses() {
        assert_eq!(
            ordered("web api lib", "lib>api lib>web"),
            "lib web<lib api<lib"
        );
        assert_eq!(
            ordered("web api lib", "lib>api api>web"),
            "lib api<lib web<api"
        );
        assert_eq!(ordered("web api", ""), "web api");
        assert_eq!(ordered("", "lib>api"), "");
    }

    #[test]
    fn a_project_that_stays_as_it_is_passes_on_what_it_gets() {
        assert_eq!(
            ordered("web lib", "lib>sdk sdk>core core>sdk core>web"),
            "lib web<lib"
        );
        // Two links between the same projects are one reason to wait.
        assert_eq!(
            ordered("web lib", "lib>web lib>web lib>sdk sdk>web"),
            "lib web<lib"
        );
    }

    #[test]
    fn a_circle_runs_one_after_the_other_as_proposed() {
        assert_eq!(ordered("web api", "api>web web>api"), "web* api*<web");
        assert_eq!(ordered("api web", "api>web web>api"), "api* web*<api");
        assert_eq!(ordered("c a b", "a>b b>c c>a"), "c* a*<c b*<a");
        // Also when the way back goes through a project that does not change.
        assert_eq!(
            ordered("api web", "api>web web>sdk sdk>api"),
            "api* web*<api"
        );
    }

    #[test]
    fn what_is_around_a_circle_keeps_its_place() {
        let links = "lib>web api>web web>api api>docs";
        assert_eq!(
            ordered("docs web api lib", links),
            "lib web*<lib api*<web docs<api"
        );
    }

    /// Whatever the links are: everything has a place, nothing waits for itself or for what comes later, and of two
    /// parts where one gives something to the other, one waits for the other, directly or through others.
    #[test]
    fn it_holds_for_every_four_projects() {
        let projects = ids("a b c d");
        let pairs: Vec<(usize, usize)> = (0..4)
            .flat_map(|a| (0..4).map(move |b| (a, b)))
            .filter(|(a, b)| a != b)
            .collect();
        for chosen in 0..1_u32 << pairs.len() {
            let on = pairs
                .iter()
                .enumerate()
                .filter(|(i, _)| chosen & (1 << i) != 0);
            let links: Vec<(Id, Id)> = on
                .map(|(_, (a, b))| (projects[*a].clone(), projects[*b].clone()))
                .collect();
            let places = order(&projects, &links);
            assert_eq!(places.len(), 4, "{links:?}");
            let at = |id: &Id| places.iter().position(|p| p.project_id == *id).unwrap();
            let mut before: Vec<HashSet<usize>> = Vec::new();
            for (i, place) in places.iter().enumerate() {
                let mut all = HashSet::new();
                for other in place.waits_for.iter().map(at) {
                    assert!(other < i, "{links:?} {places:?}");
                    all.insert(other);
                    all.extend(before[other].iter().copied());
                }
                before.push(all);
            }
            for (from, to) in &links {
                let (from, to) = (at(from), at(to));
                assert!(
                    before[to].contains(&from) || before[from].contains(&to),
                    "{links:?} {places:?}"
                );
                if !places[to].in_circle {
                    assert!(before[to].contains(&from), "{links:?} {places:?}");
                }
            }
        }
    }
}
