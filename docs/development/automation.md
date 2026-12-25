# What GitHub does by itself

| When | What | File |
|---|---|---|
| A pull request, and a push to `main` | Tests, lints, dependencies, the workflows themselves. "All checks" is the sum. | `ci.yml` |
| The same, and every day | Tests the website, and builds it from `main` | `site.yml` |
| A tag `v*` | Checks, builds, tries and publishes a [release](releases.md) | `release.yml` |
| A person publishes or takes back a release | Builds the website again | `published.yml` |
| Every week | Pull requests with new versions of dependencies | `dependabot.yml` |

## Rules for a workflow

- Every action is pinned to a commit, with its version behind it. Dependabot keeps both new.
- A workflow may only read. A job that must write says so itself, and says why.
- A release uses no cache: it comes only from the commit and the lock files.
- Text from outside, such as the title of a pull request, goes through `env`, never straight into a script.
