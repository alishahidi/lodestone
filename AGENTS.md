# Lodestone: guide for AI coding tools

Lodestone is an open-source desktop app that runs a person's own Claude Code as a supervised team: plans, tasks in git
worktrees, checks, live steering, a library of agent instructions, and budgets.

## Read what the task needs

- [What it is for](docs/product/vision.md), its [known limits](docs/product/known-limits.md) and the [roadmap](docs/product/roadmap.md)
- [Rules](docs/development/rules.md): before you change code
- [Architecture](docs/architecture/overview.md), and [decisions](docs/architecture/decisions.md) with their reasons
- [Design](docs/design/README.md): for any screen
- [Known problems](docs/development/known-problems.md): before you fight a tool

Trust git and the tests more than a document.

## Before you say that it is done

1. Every check in [getting started](docs/development/getting-started.md) passes. Never loosen a check.
2. A new behaviour has a test, and a corrected mistake has one that failed before.
3. A new decision or a surprise is written down in its document.
4. Say what you could not check.

## Ask a person first

- Before you add telemetry, or anything that sends data.
- Before you add a dependency whose licence is unclear or does not fit Apache-2.0.
- Before you delete files outside this repository.
