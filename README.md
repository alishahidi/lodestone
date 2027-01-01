<div align="center">

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/design/logo/word-on-light.svg">
  <img src="docs/design/logo/word-on-dark.svg" alt="Lodestone" width="340">
</picture>

### Run AI coding agents as a team, and stay in charge.

Say what you want. Lodestone plans it, runs the tasks side by side, checks the results, and shows you everything.

[![CI](https://github.com/alishahidi/lodestone/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/alishahidi/lodestone/actions/workflows/ci.yml) [![Apache-2.0](https://img.shields.io/badge/licence-Apache--2.0-5b7f9e)](LICENSE) [![Alpha](https://img.shields.io/badge/status-alpha-b7791f)](#alpha)

</div>

```bash
curl -fsSL https://raw.githubusercontent.com/alishahidi/lodestone/main/install.sh | sh
```

<div align="center">

**Works today with [Claude Code](https://docs.anthropic.com/en/docs/claude-code) on Linux.** Other AIs, Windows and macOS are [planned](docs/product/roadmap.md).

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/live-light.png">
  <img src="docs/images/live-dark.png" alt="Three tasks run side by side, each with its log. Two others wait for an answer.">
</picture>

</div>

<table>
<tr>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/understood-light.png">
  <img src="docs/images/understood-dark.png" alt="A talk: what can go wrong with a merge, the tests that passed, and what to look at before it lands">
</picture>

**One line from your words to the result**<br>It works in a safe copy, tests it, and says what to look at. A merge waits for your click when something was found, or when your team shares the branch.

</td>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/ask-light.png">
  <img src="docs/images/ask-dark.png" alt="A session asks to run a command: Allow once, Deny, Always allow">
</picture>

**It asks before risky steps**<br>A command that reaches outside the project waits for you.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/review-light.png">
  <img src="docs/images/review-dark.png" alt="The changes of a task, verified, waiting for approval">
</picture>

**Checked before you look**<br>Each planned task must pass your own tests and a review. Nothing is committed or pushed until you click.

</td>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/budget-light.png">
  <img src="docs/images/budget-dark.png" alt="Tokens per day by model, below the limits">
</picture>

**Limits that hold**<br>Set a budget for a day, a project or a task. It warns, pauses and stops for you.

</td>
</tr>
</table>

Also: each task in its own git worktree, one change across several projects, going back to a checkpoint, and one library of rules, agents and skills for all your projects. [Everything it does](docs/product/vision.md)

**No account, no server, no telemetry.** It uses your own Claude Code plan or key, and its work counts against your limits. It asks GitHub once a day for a newer version if you allow it, and sends nothing about you.

## Install

You need Linux on x86_64 (Ubuntu 22.04, Debian 12, Fedora 36, or newer), git, and Claude Code, signed in.

The line at the top finds your system, checks the download, and adds Lodestone to your menu. Run it again to update. Lodestone tells you when there is a new version, if you allow it, and never installs one by itself.

```bash
# For your user only, without root
curl -fsSL https://raw.githubusercontent.com/alishahidi/lodestone/main/install.sh | sh -s -- --appimage

# Remove it, and keep your data
curl -fsSL https://raw.githubusercontent.com/alishahidi/lodestone/main/install.sh | sh -s -- --remove
```

Want to read it first? [install.sh](install.sh). Prefer a file? [Releases](https://github.com/alishahidi/lodestone/releases) have `.deb`, `.rpm`, AppImage and their checksums.

Then open **Lodestone** from your menu, add a project, and write what you want.

## Alpha

> [!WARNING]
> Things can break, and can change from one version to the next. Commit or back up your work before you try it, and read the [known limits](docs/product/known-limits.md).

[Report a problem](https://github.com/alishahidi/lodestone/issues/new/choose) · [Contribute](CONTRIBUTING.md) · [Build it yourself](docs/development/getting-started.md) · [Security](SECURITY.md) · [Changes](CHANGELOG.md) · [Architecture](docs/architecture/overview.md)

<sub>[Apache License 2.0](LICENSE). An independent project, not affiliated with Anthropic. Claude is a trademark of Anthropic.</sub>
