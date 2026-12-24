# Lodestone

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/design/logo/lodestone-opening-light.gif">
  <img src="docs/design/logo/lodestone-opening-dark.gif" alt="The Lodestone magnet opens into the word lodestone" width="480">
</picture>

A desktop app that runs AI coding agents as a calm, supervised team. You say what you want. Lodestone plans it, runs the
tasks in git worktrees, checks each result, and lets you watch and steer. The work comes into your folder, and nothing is
committed or pushed before you click. No account, no server, no telemetry.

Today it works with your own Claude Code on Linux. Other AIs, Windows and macOS are [planned](docs/product/roadmap.md).

> [!WARNING]
> **This is an alpha.** Things can break, and can change from one version to the next. Commit your work or back it up before you
> try it, and read the [known limits](docs/product/known-limits.md).

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/home-light.png">
  <img src="docs/images/home-dark.png" alt="Home of a workspace: what needs you, the budget, what finished lately, and the projects">
</picture>

## What it does

- **Plans first.** It says what it understood, asks when something is unclear, and starts after your yes.
- **Checks the work.** Each task runs in a worktree of its own. The commands of your project and a review decide whether it passes.
- **Shows every run live.** Write to a session, pause it, answer its questions, or go back to a checkpoint.
- **Asks before risky steps.** A guard refuses or asks about commands such as a push or a change outside the project.
- **Works in several projects at once,** in the order in which they depend on each other.
- **Keeps one library** of rules, agents, skills, hooks and commands for all your sessions.
- **Keeps a budget** for a day, a workspace, a project and a task.

[Everything it does](docs/product/vision.md)

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/live-light.png">
  <img src="docs/images/live-dark.png" alt="Live: three tasks side by side, each with its log, and what waits for you above them">
</picture>

## Install

You need Linux on x86_64 (Ubuntu 22.04, Debian 12, Fedora 36, or newer), git, and
[Claude Code](https://docs.anthropic.com/en/docs/claude-code), signed in. Lodestone uses your own plan or key, so its work counts
against your limits.

Take a file from the [releases](https://github.com/alishahidi/lodestone/releases):

```bash
sudo apt install ./Lodestone_*_amd64.deb      # Debian, Ubuntu
sudo dnf install ./Lodestone-*.x86_64.rpm     # Fedora
chmod +x Lodestone_*.AppImage && ./Lodestone_*.AppImage     # any other, needs FUSE 2
```

`sha256sum --check --ignore-missing SHA256SUMS` compares a file with its sum, and
`gh attestation verify <file> --repo alishahidi/lodestone` shows that it was built here from this code.

## First steps

1. Start Lodestone. Setup looks for git and Claude Code, and says how to repair what is missing.
2. Add a project: a folder with a git repository and at least one commit.
3. Write what you want, read what Lodestone understood, and start it.
4. Watch it on Live. When it is done, look at the changes in your folder and commit them.

Your data stays in `~/.local/share/dev.lodestone.app`.

## Help

- [Report a problem](https://github.com/alishahidi/lodestone/issues/new/choose). In the app, "Alpha" beside the logo fills in the version.
- [Contribute](CONTRIBUTING.md), and [build it yourself](docs/development/getting-started.md)
- [Security problems](SECURITY.md), in private please
- [Changes](CHANGELOG.md), [roadmap](docs/product/roadmap.md), [architecture](docs/architecture/overview.md)

## Licence

[Apache License 2.0](LICENSE). Lodestone is an independent project and is not affiliated with Anthropic. Claude is a trademark of
Anthropic.
