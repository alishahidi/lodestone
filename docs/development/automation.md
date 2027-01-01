# What GitHub does by itself

| When | What | File |
|---|---|---|
| A pull request, and a push to `main` or `release/**` | Tests, lints, dependencies, the workflows themselves. "All checks" is the sum. | `ci.yml` |
| The same, and every day | Tests the website, and publishes the one of the newest release | `site.yml` |
| A tag `v*` | Checks, builds, tries and publishes a [release](releases.md) | `release.yml` |
| A person publishes or takes back a release | Builds the website again | `published.yml` |
| A pull request, a push to `main`, and every week | Looks for security mistakes in the code | `codeql.yml` |
| A push to `main`, and every week | Looks at the safety of the repository itself | `scorecard.yml` |
| Every six hours | Labels open pull requests by the files that they change | `tidy.yml`, `labeler.yml` |
| Every six hours | Closes issues that wait for their reporter | `tidy.yml` |
| Every week | Pull requests with new versions of dependencies | `dependabot.yml` |

## An issue, from its first day

1. It comes in through a form, with `bug` or `enhancement`, and `needs triage`.
2. Somebody reads it, takes `needs triage` off, and adds an area such as `guard`. Good ones to begin with get `good first issue`.
3. When only the reporter knows more, ask, and set `needs info`. An answer within 14 days takes it off when the bot has reminded
   them; otherwise take it off yourself. Four weeks without an answer close the issue.
4. A security problem never becomes an issue: see [SECURITY.md](../../SECURITY.md).

## Rules for `main`

Two rulesets of the repository hold for everybody, also for its owner, and have no exception:

- **"main stays whole":** nobody deletes `main` or writes over it.
- **"main stays green":** only a commit that "All checks" passed gets there. For a pull request its newest commit counts. A direct
  push is taken when the same commit passed on another branch first, which is how a [release](releases.md) gets there.

A pull request does not have to be up to date with `main` first, so two that are green alone can be red together. CI on `main` shows it.

To take the second one back: GitHub, Settings, Rules, Rulesets, "main stays green", Delete.

## Rules for a workflow

- Every action is pinned to a commit, with its version behind it. Dependabot keeps both new.
- A workflow may only read. A job that must write says so itself, and says why.
- A release uses no cache: it comes only from the commit and the lock files.
- Text from outside, such as the title of a pull request, goes through `env`, never straight into a script.
