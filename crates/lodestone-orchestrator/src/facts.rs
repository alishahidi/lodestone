//! What is known about how a project works with git, and where that is from. The user's own words come first, then what git
//! says. Nobody guesses.

use std::path::Path;

use lodestone_context::secrets::{is_secret, mask};
use lodestone_domain::branches::is_shared;
use lodestone_domain::facts::{usual_pattern, ProjectFacts, USUAL_PATTERN};
use lodestone_domain::git_now::{usual_finish, usual_target};
use lodestone_domain::{BranchSettings, Fact, Finish, Project};
use lodestone_git::{Git, GitError, Vcs};
use lodestone_store::Store;

use crate::run::TaskError;

/// How many commits are read to see how a project works.
const READ: &str = "--max-count=200";
/// Where a fact is from that the user wrote in the settings.
const SAID: &str = "your settings";
/// Most characters of a change that a session is told.
const MAX_CHANGE: usize = 40_000;
/// Most names in a list for a session.
const MAX_LISTED: usize = 80;

/// Files that often say how a team works.
const RULE_FILES: [&str; 5] = [
    "CONTRIBUTING.md",
    ".github/CONTRIBUTING.md",
    "docs/CONTRIBUTING.md",
    "CLAUDE.md",
    "AGENTS.md",
];
/// Files with the text that pull requests begin with.
const TEMPLATES: [&str; 5] = [
    ".github/pull_request_template.md",
    ".github/PULL_REQUEST_TEMPLATE.md",
    "pull_request_template.md",
    "PULL_REQUEST_TEMPLATE.md",
    ".gitlab/merge_request_templates/Default.md",
];
/// Longest of these files that is read.
const MAX_FILE: u64 = 100_000;

/// The program that makes a pull request at an address, by the name of its host.
pub fn tool_for(address: &str) -> Option<&'static str> {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split('/').next().unwrap_or_default();
    // A path on this computer has no host.
    if host.is_empty() || !(address.contains("://") || host.contains(':')) {
        return None;
    }
    let host = host.to_ascii_lowercase();
    if host.contains("github") {
        Some("gh")
    } else if host.contains("gitlab") {
        Some("glab")
    } else {
        None
    }
}

/// The text of a file of the project. `None` when it is not there, is no text, or leads out of the project.
pub fn text_in(root: &Path, file: &str) -> Option<String> {
    let path = root.join(file).canonicalize().ok()?;
    let is_own = path.starts_with(root.canonicalize().ok()?);
    let is_short = path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
    (is_own && is_short).then(|| std::fs::read_to_string(path).ok())?
}

/// A patch without the files that may hold secrets.
pub fn without_secrets(patch: &str) -> String {
    const START: &str = "diff --git ";
    let is_told = |part: &&str| {
        let line = part.lines().next().unwrap_or_default();
        let names = line.trim_end_matches('"').replace("\"a/", "a/");
        let names = names.replace("\" \"b/", " b/").replace("\"b/", "b/");
        let own = names.rsplit_once(" b/").map(|(_, name)| name);
        own.is_some_and(|name| !is_secret(name))
    };
    let patch = format!("\n{patch}");
    let parts = patch.split("\ndiff --git ").skip(1).filter(is_told);
    let told: Vec<String> = parts.map(|p| format!("{START}{p}")).collect();
    mask(&told.join("\n"))
}

/// What git and the settings say about a project.
#[derive(Debug)]
pub struct Facts {
    settings: BranchSettings,
    /// The remote, when there is one.
    pub remote: Option<String>,
    /// The remote is at a host with pull requests.
    has_requests: bool,
    /// The main branch, when somebody says which it is.
    main: Option<Fact<String>>,
    /// Where earlier work went.
    usual: Option<Fact<String>>,
    /// The targets that the user chose, the newest first.
    chosen: Vec<(String, String)>,
    /// New branches of Lodestone, each with how the user wanted it to end.
    ends: Vec<(String, Finish)>,
    /// Every branch, here and on the remote.
    pub branches: Vec<String>,
    /// The branch that is checked out.
    pub here: Option<String>,
}

impl Facts {
    /// Reads them. Nothing is fetched, and nothing changes.
    pub async fn read(store: &Store, project: &Project) -> Result<Self, TaskError> {
        let root = Path::new(&project.root_path);
        let settings = project.settings.branches.clone();
        let remote = Git.remote(root).await?;
        let has_requests = remote.as_ref().is_some_and(|(_, a)| tool_for(a).is_some());
        let remote = remote.map(|(name, _)| name);
        let mut branches = match &remote {
            Some(remote) => Git.remote_branches(root, remote).await?,
            None => Vec::new(),
        };
        for own in Git.branches(root).await? {
            if !branches.contains(&own.name) {
                branches.push(own.name);
            }
        }
        let main = match (&settings.main, &remote) {
            (Some(main), _) => Some(Fact::new(main.clone(), SAID)),
            (None, Some(remote)) => Git
                .remote_main(root, remote)
                .await?
                .map(|m| Fact::new(m, format!("the main branch of {remote}"))),
            (None, None) => None,
        };
        let own = main.as_ref().map(|m| m.value.as_str());
        // The shared ones are looked for most often.
        branches.sort_by_key(|b| !is_shared(b) && Some(b.as_str()) != own);
        let merges = ["--merges", READ, "--branches", "--remotes"];
        let merges = Git.messages(root, &merges).await?;
        let usual = usual_target(&merges, own).filter(|t| branches.contains(&t.value));
        let known = store.known_branches(&project.id).await?;
        let ends = known.into_iter().filter(|b| !b.is_users);
        Ok(Self {
            settings,
            remote,
            has_requests,
            main,
            usual,
            chosen: store.chosen_targets(&project.id).await?,
            ends: ends.map(|b| (b.name, b.finish)).collect(),
            branches,
            here: Git.folder(root).await?.branch,
        })
    }

    /// Why the team shares a branch. `None` when it does not, as far as anybody knows.
    fn shared_by(&self, name: &str) -> Option<String> {
        let is = |fact: &Option<Fact<String>>| fact.as_ref().is_some_and(|f| f.value == name);
        if self.settings.protected.iter().any(|p| p == name) {
            Some(SAID.into())
        } else if is(&self.main) {
            self.main.as_ref().map(|m| m.why.clone())
        } else if self.settings.target.as_deref() == Some(name) {
            Some("work goes into it, by your settings".into())
        } else if let Some(usual) = self.usual.as_ref().filter(|u| u.value == name) {
            Some(usual.why.clone())
        } else if self.chosen.iter().any(|(_, target)| target == name) {
            Some("you chose it as a target".into())
        } else if is_shared(name) {
            Some("its name".into())
        } else {
            None
        }
    }

    /// Whether the team shares a branch.
    pub fn is_shared(&self, name: &str) -> bool {
        self.shared_by(name).is_some()
    }

    /// Where work goes, by everything but the branch itself, the strongest first.
    fn targets(&self) -> impl Iterator<Item = Fact<String>> + '_ {
        let said = self.settings.target.clone();
        let last = self.chosen.first().map(|(_, target)| target.clone());
        let last = last.map(|t| Fact::new(t, "you chose it for your last branch"));
        let all = [
            said.map(|t| Fact::new(t, SAID)),
            last,
            self.usual.clone(),
            self.main.clone(),
        ];
        all.into_iter()
            .flatten()
            .filter(|t| self.branches.contains(&t.value))
    }

    /// The target that the user chose for this branch, when it is still there.
    pub fn chosen_for(&self, branch: &str) -> Option<String> {
        let own = self.chosen.iter().find(|(name, _)| name == branch);
        let own = own.map(|(_, target)| target);
        own.filter(|t| self.branches.contains(t)).cloned()
    }

    /// Where the work of a branch goes. What the user said comes first.
    pub fn target_of(&self, branch: &str) -> Option<Fact<String>> {
        let own = self.chosen_for(branch);
        let own = own.map(|target| Fact::new(target, "you chose it"));
        own.into_iter()
            .chain(self.targets())
            .find(|t| t.value != branch)
    }

    /// How the work of a branch gets to its target.
    pub async fn finish(
        &self,
        root: &Path,
        branch: Option<&str>,
        target: Option<&Fact<String>>,
    ) -> Result<Fact<Finish>, GitError> {
        let usual = self.usual_finish(root, target).await?;
        let own = self
            .ends
            .iter()
            .find(|(name, _)| Some(name.as_str()) == branch);
        // It gets the usual one by itself. Another one was a choice.
        Ok(match own {
            Some((_, own)) if *own != usual.value => {
                Fact::new(*own, "you chose it for this branch")
            }
            _ => usual,
        })
    }

    async fn usual_finish(
        &self,
        root: &Path,
        target: Option<&Fact<String>>,
    ) -> Result<Fact<Finish>, GitError> {
        if let Some(finish) = self.settings.finish {
            return Ok(Fact::new(finish, SAID));
        }
        if self.remote.is_none() {
            return Ok(Fact::new(Finish::Merge, "there is no remote"));
        }
        if let Some(target) = target {
            let there = Git.as_shared(root, self.remote.as_deref(), &target.value);
            if let Some(there) = there.await? {
                let last = ["--first-parent", READ, &there];
                let last = Git.messages(root, &last).await?;
                if let Some(seen) = usual_finish(&last) {
                    return Ok(seen);
                }
            }
        }
        Ok(match self.has_requests {
            true => Fact::new(Finish::PullRequest, "the remote has pull requests"),
            false => Fact::new(Finish::Merge, "no pull request was found"),
        })
    }

    /// Where a new branch starts. `None` when nobody can say.
    pub fn base(&self) -> Option<Fact<String>> {
        if let Some(base) = &self.settings.base {
            return Some(Fact::new(base.clone(), SAID));
        }
        let here = self.here.clone();
        let shared = here.clone().filter(|h| self.is_shared(h));
        let shared = shared.map(|h| Fact::new(h, "you have it checked out"));
        shared
            .or_else(|| self.targets().next())
            .or_else(|| here.map(|h| Fact::new(h, "you have it checked out")))
    }

    /// How new branches are named.
    pub fn pattern(&self) -> Fact<String> {
        let said = self.settings.pattern.clone().map(|p| Fact::new(p, SAID));
        said.or_else(|| usual_pattern(&self.own_names()))
            .unwrap_or_else(|| Fact::new(USUAL_PATTERN.into(), "nothing says something else"))
    }

    /// The branches of people, without those that are shared.
    fn own_names(&self) -> Vec<String> {
        let own = self.branches.iter().filter(|b| !self.is_shared(b));
        own.cloned().collect()
    }

    /// All of them, for the user.
    pub async fn all(&self, root: &Path) -> Result<ProjectFacts, GitError> {
        let target = self.targets().next();
        let shared = self.branches.iter();
        let there = |files: &[&str]| -> Vec<String> {
            let found = files.iter().filter(|f| text_in(root, f).is_some());
            found.map(|f| (*f).to_owned()).collect()
        };
        Ok(ProjectFacts {
            finish: self.usual_finish(root, target.as_ref()).await?,
            main: self.main.clone(),
            target,
            base: self.base(),
            pattern: self.pattern(),
            shared: shared
                .filter_map(|b| Some(Fact::new(b.clone(), self.shared_by(b)?)))
                .collect(),
            style: style(root).await?,
            template: there(&TEMPLATES).into_iter().next(),
            rule_files: there(&RULE_FILES),
            branches: self.branches.clone(),
        })
    }

    /// The same as text for a session, and how the folder stands.
    pub async fn told(&self, root: &Path) -> Result<String, GitError> {
        let folder = Git.folder(root).await?;
        let mut lines = Vec::new();
        match &self.here {
            None => lines.push("No branch is checked out.".to_owned()),
            Some(here) => {
                let shared = match self.is_shared(here) {
                    true => " The team shares it.",
                    false => "",
                };
                lines.push(format!("Checked out: {here}.{shared}"));
                if let Some(target) = self.target_of(here).filter(|_| shared.is_empty()) {
                    lines.push(format!("Its work goes to: {}.", target.value));
                }
            }
        }
        lines.push(format!("Files that are not committed: {}.", folder.changed));
        lines.push(match &self.remote {
            Some(remote) => format!("The remote: {remote}."),
            None => "There is no remote.".into(),
        });
        let named: Vec<&str> = self.branches.iter().map(String::as_str).collect();
        let named = named[..named.len().min(MAX_LISTED)].join(", ");
        lines.push(format!("The branches: {named}."));
        Ok(lines.join("\n"))
    }

    /// The same with the changes that are not in the target yet, for a session that is asked about them. `state` is the folder
    /// as a commit.
    pub async fn told_with_changes(&self, root: &Path, state: &str) -> Result<String, GitError> {
        let mut text = self.told(root).await?;
        let head = Git.head(root).await?;
        let mut add = |title: String, patch: &str| {
            let patch = without_secrets(patch);
            let cut: String = patch.chars().take(MAX_CHANGE).collect();
            let more = if cut.len() < patch.len() {
                "\n(The rest is too long to show. Read the files.)"
            } else {
                ""
            };
            if !cut.trim().is_empty() {
                text += &format!("\n\n{title}:\n\n{cut}{more}");
            }
        };
        if state != head {
            add("Not committed".into(), &Git.show(root, state).await?);
        }
        let target = self.here.as_deref().filter(|h| !self.is_shared(h));
        if let Some(target) = target.and_then(|h| self.target_of(h)) {
            let remote = self.remote.as_deref();
            if let Some(there) = Git.as_shared(root, remote, &target.value).await? {
                let patch = Git.change_since(root, &there).await?;
                add(
                    format!("Committed, and not in {} yet", target.value),
                    &patch,
                );
            }
        }
        Ok(text)
    }
}

/// First lines of the last commits that somebody wrote.
pub async fn style(root: &Path) -> Result<Vec<String>, GitError> {
    let last = Git
        .messages(root, &["--no-merges", "--max-count=5", "HEAD"])
        .await?;
    let first = last.iter().filter_map(|m| m.lines().next());
    Ok(first.map(str::to_owned).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_told_without_files_that_may_hold_secrets() {
        let patch = "diff --git a/.env b/.env\n+KEY=1\ndiff --git a/a.py b/a.py\n+diff --git a/x b/.env\n+x\ndiff --git \"a/\\303/.env\" \"b/\\303/.env\"\n+KEY=2\n";
        let told = without_secrets(patch);
        assert!(told.starts_with("diff --git a/a.py b/a.py"), "{told}");
        assert!(told.contains("+x") && !told.contains("KEY="), "{told}");
    }
}
