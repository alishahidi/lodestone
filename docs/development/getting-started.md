# Getting started

## Needs

- Rust 1.95 or newer (with rustfmt and clippy)
- Node.js 22 or newer, pnpm 12
- The Tauri system packages for your OS: https://tauri.app/start/prerequisites/
- `git`
- Claude Code, signed in, only for real runs. Tests use recorded runs.

On Debian or Ubuntu, `scripts/setup-dev.sh` installs the system packages. Read it before running it.

## Run

```bash
pnpm install
pnpm tauri dev                               # the desktop app
pnpm --filter @lodestone/ui dev:mock         # the UI in a browser, with an in-memory backend
```

The browser mock reads `?mock=empty` (no data), `?mock=setup` (Claude Code missing), `?mock=error` (reading projects
and planning runs fail), `?mock=retry` (Claude Code is asked again), `?mock=wait` (a planning run goes on
until it is cancelled), `?mock=lost` (the same, without a connection), `?mock=working` (the work on a task goes on until
it is stopped), `?mock=human` (a task needs a person), `?mock=many` (a long board, and a task with 200 checkpoints),
`?mock=huge` (a thousand tasks), `?mock=slow` (nothing is ever read), `?mock=fail` (all reading fails), `?mock=long` (very long names),
`?mock=secret` (a new file that may hold secrets is in the folders), `?mock=persian` (titles and requests in Persian),
`?mock=circles` (sessions that went in circles, and subagents) `?mock=own` (sessions that the user started) `?mock=clear` (a request leaves no
questions), `?mock=update` (a newer Lodestone is out) and `?mock=newcomer` (the question about updates has no answer yet) from the URL.

## Check (all must pass before a commit)

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace            # also regenerates app/ui/src/bindings.ts
pnpm lint && pnpm typecheck && pnpm test && pnpm build
pnpm --filter @lodestone/ui test:browser     # sizes, scrolling, focus and motion in a real browser
```

Work on tasks needs `lodestone-hook` and `lodestone-mcp-server` next to the program that runs, and "Go on by hand" needs `lodestone`. `pnpm tauri dev` and
`cargo test --workspace` build them. For the tests of one crate, run
`cargo build -p lodestone -p lodestone-hook -p lodestone-mcp-server` first.

The browser tests need Chromium, installed once inside `node_modules` (see below).

After a change of the app that the website shows, or of the website itself, also (see [its README](../../site/README.md)):

```bash
cd site && pnpm install && pnpm browser:install      # once
cd site && pnpm format:check && pnpm lint && pnpm check && pnpm test && pnpm test:browser
cd site && pnpm preview                              # the page at http://localhost:4321; preview:release shows it after a release
```

## Other commands

```bash
cargo test -p lodestone-app --test speed_test --release -- --ignored --nocapture --test-threads=1   # how long the screens wait with 12,000 tasks, a large repository and a long log
bash scripts/sqlx-prepare.sh                         # after any SQL or migration change
cd app/ui && PLAYWRIGHT_BROWSERS_PATH=0 pnpm exec playwright install chromium   # once
cd app/ui && SHOTS=1 pnpm exec playwright test screenshots   # every screen, both themes, two sizes
cargo run -p lodestone-planner --example check_plan crates/lodestone-planner/examples/plans/broken.json   # check a plan
cargo run -p lodestone-orchestrator --example repo_map -- /path/to/project "src/billing/**"   # the map a task there would get
cargo run -p lodestone-planner --example planning_run -- size "Add a dark theme" /path/to/project   # real claude, spends tokens
cargo test -p lodestone-runner --test fixtures_test -- --ignored real_claude_hello   # real claude, spends tokens
cargo test -p lodestone-orchestrator --test design_test -- --ignored   # pictures with the real Playwright, needs the Chromium of the UI tests, spends nothing
cargo test -p lodestone-orchestrator --test proof_test -- --ignored --nocapture   # whether the real Claude Code asks the guard, spends nothing
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_researches   # research with the web, then a screen that is reviewed from pictures, spends tokens
cargo test -p lodestone-orchestrator --test design_test -- --ignored --nocapture real_claude   # the design review of a bad screen, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_does   # does one small task in a temporary repository, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture stopped_by_a_budget   # a limit stops a session, then the work goes on, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture reports_a_blocker   # a task that cannot be done, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_asks   # asks before it works outside its folder, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_is_told   # is led away from its task and told so, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_is_steered   # gets messages, is paused, goes on, and another is cancelled, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_goes_back   # goes back to a checkpoint in three ways, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_goes_in_circles   # a subagent, then the same error again and again, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_works_with   # a setup is imported, and a task uses its rule, skill and hook, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_tells   # a task tells a linked project what changed, and the next one there uses it, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_changes   # one request for several projects, twice: in order, and in a circle, spends tokens
cargo test -p lodestone-library --test claude_test -- --ignored --nocapture   # whether it reads the files of a library, spends tokens
cargo test -p lodestone-inbox --test claude_test -- --ignored --nocapture   # what it proposes for notes, a picture and a long chat, and for a library with doubles, spends tokens
cargo test -p lodestone-planner --test understand_test -- --ignored --nocapture   # whether 25 requests are understood, in English and Persian, spends tokens
cargo test -p lodestone-planner --test changes_test -- --ignored --nocapture   # plans one change in four small projects, spends tokens
cargo test -p lodestone-app --test commands_test -- --ignored --nocapture real_claude_plans   # plans a large request, takes minutes, spends tokens
# a whole plan on a copy of a project, spends tokens; with LODESTONE_REAL_KILL=2 Lodestone is killed during the second task
LODESTONE_REAL_PROJECT=/path/to/project LODESTONE_REAL_REQUEST="What to build" cargo test -p lodestone-app --test real_plan_test -- --ignored --nocapture
```

## Try the real window with invented projects

Never try a new screen with your own projects. This makes three small invented projects in a folder of their own, and opens the window with them:

```bash
T=$PWD/target/trial
LODESTONE_TRIAL=$T cargo test -p lodestone-app --test trial_test -- --ignored   # once; the folder must not be there yet
XDG_DATA_HOME=$T/data pnpm tauri dev
```

`billing-api` has a plan that goes on with "Resume project". That starts the real Claude Code and spends tokens.

## Where things are

| Path | Holds |
| --- | --- |
| `crates/` | The Rust core, one crate per concern: see [architecture](../architecture/overview.md) |
| `bins/` | The hook and MCP server binaries |
| `app/src-tauri` | The Tauri shell: commands and events |
| `app/ui` | The React UI; `src/mock` is the browser backend, `e2e` the Playwright tests |
| `migrations/` | SQLite migrations |
| `prompts/`, `skills-builtin/` | Prompt templates ([how to use your own](../../prompts/README.md)) and built-in skills |
| `docs/` | Product, architecture, development and design |
| `site/` | The website, a project of its own: see [its README](../../site/README.md) |
