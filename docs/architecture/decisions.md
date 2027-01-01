# Decisions

Why Lodestone is built as it is, oldest first. A later decision can change an earlier one, and says so. Missing numbers
were only about the order of the work. "The spec" is the first plan of the product.

## D1. Claude Code CLI flags (checked against `claude` 2.1.353)
- `--max-turns` is not in `claude --help` but is accepted (a headless test with `--max-turns 2` exited 0). We use it and treat it as a hidden flag that may change.
- Also available and useful: `--permission-prompts none` (anything that would prompt is denied instead of hanging a headless run), `--json-schema` (structured output), `--max-budget-usd`, `--strict-mcp-config`, `--setting-sources`, `--no-session-persistence`.
- `--verbose` is required with `-p --output-format stream-json`.
- The stream contains event types beyond the spec's list (`system/hook_started`, `system/hook_response`, `rate_limit_event`). The parser must tolerate them.
- The `--model` alias passed is not always the model that answers (the init event reported `claude-haiku-5-5` while the reply came from `claude-sonnet-5-5`). Usage accounting uses the model names in the stream, not the requested alias.
- User-level hooks and plugins are injected into headless runs (about 26k cache tokens for a "hello"). Planned for the runner: pass `--setting-sources project,local` by default so the user's personal setup doesn't inflate every run. It will be a project setting.

## D2. TypeScript pinned to 6.0.x
TypeScript 7 is current, but `typescript-eslint` 8.x supports `<6.1`. Pinned `~6.0.0` until typescript-eslint supports 7.

## D3. Root `package.json` + pnpm workspace
The spec runs `pnpm tauri dev`, `pnpm lint`, `pnpm typecheck` and `pnpm build`. A root `package.json` holds the Tauri CLI and forwards scripts to `app/ui`, so every command runs from the repo root.

## D4. Lints
Workspace lints: `missing_docs = warn` and `clippy::unwrap_used = warn` (both errors under `-D warnings`); `unsafe_code = forbid`. `clippy.toml` allows `unwrap`/`expect` in tests.

## D5. Process killing without `unsafe`
Unix: `Command::process_group(0)` plus `kill -TERM/-KILL -<pgid>` through the `kill` binary. Windows: `taskkill /T /F /PID`. This avoids FFI and keeps `unsafe_code = forbid`.

## D6. sqlx 0.8 instead of 0.9
sqlx 0.9 requires rustc 1.94; the Ubuntu toolchain here is 1.93. sqlx 0.8.6 has the same compile-time-checked macros. Revisit when the toolchain moves past 1.94.

## D7. Offline query data without sqlx-cli
`scripts/sqlx-prepare.sh` builds a scratch database from `migrations/` (with python3's sqlite3) and compiles the store with `SQLX_OFFLINE_DIR=.sqlx`. The macros then write the same files `cargo sqlx prepare` would. CI sets `SQLX_OFFLINE=true`. Run the script after changing any query or migration.

## D8. Storage conventions
- Timestamps are Unix milliseconds (`INTEGER`), so the UI gets plain numbers and sorting is trivial.
- List fields (`tags`, `scope_paths`, `context_files`, `acceptance_criteria`) are JSON arrays in TEXT columns. `depends_on` is a real join table (`task_dependencies`) with foreign keys, so a dependency on a missing task fails at insert time.
- Document history is kept in `document_versions` (full content per version) for the Plan tab's version history.
- Extra task columns beyond the spec: `commit_sha` (needed for revert and diff) and `status_reason` (the readable explanation shown for `needs_human`/`failed`).
- Extra skill column: `enabled` (the Skills screen has enable/disable).
- `app_settings` key/value table for app-level settings.

## D9. Domain rules chosen where the spec was silent
- A `skipped` dependency counts as satisfied; otherwise skipping a task would stall everything after it.
- Usage counted against budgets = input + output + cache writes + cache reads × weight (default 0.1). Cache writes are input tokens billed at a premium, so they count in full.
- Default execute settings pass `--setting-sources project,local` (see D1); editable per project.
- Workspace and project deletes remove database records only. Files on disk are never touched.

## D10. Toolchain: Rust 1.97 from Ubuntu's versioned packages
specta rc.29 (needed by tauri-specta) requires rustc 1.95. The user chose to install `rustc-1.97` and the matching cargo, clippy and rustfmt packages from apt (`scripts/setup-dev.sh` puts `/usr/lib/rust-1.97/bin` first on PATH). `rust-version` is now 1.95. sqlx stays on 0.8 for now (D6); 0.9 is possible on 1.97 but not needed.

## D11. Typed bindings with tauri-specta
- `tauri-specta =2.0.0-rc.30`, `specta =2.0.0-rc.29` (exact pins, as its docs require during the RC period). Domain and runner types derive `specta::Type` behind an optional `specta` feature, so the core crates don't depend on it.
- `dangerously_cast_bigints_to_number()`: every `i64` we send is a token count or a millisecond timestamp, far below 2^53.
- `disable_serde_phases()`: one TypeScript type per Rust type instead of separate Serialize/Deserialize variants. The only difference was optional vs nullable fields.
- `app/ui/src/bindings.ts` is regenerated by the `export_typescript_bindings` test (and on debug startup) and committed. CI fails if it is stale.
- Event names follow the spec (`run:output`, `run:usage`, ...) via `#[tauri_specta(event_name = ...)]`.

## D12. Runner details
- The prompt is written to stdin, not argv, so long context packets avoid Windows' 32K command-line limit.
- Default flags: `--permission-prompts none` (headless runs never wait on a prompt), `--strict-mcp-config`, `--setting-sources project,local`, `--no-session-persistence`.
- Usage: assistant lines repeat the same message id, so live usage is kept per message (latest wins) and summed. Live output counts are low while streaming; the final `result` event replaces the totals (it is authoritative and has the cost).
- After a cancel, buffered lines still count toward usage (those tokens were spent), but no more stream events are emitted.
- Loop detection normalizes errors (lowercase, numbers → `#`, whitespace collapsed) per tool. Three identical errors cancel with `loop_detected`. (Made more exact in D55.)
- Sign-in is checked with `claude auth status` (JSON, no tokens spent). Only `loggedIn`, `authMethod` and `subscriptionType` are kept; email and org ids are dropped. The debug screen's hello run is the optional real test prompt.
- The `real_claude_hello` test is `#[ignore]`d. Run it with `cargo test -p lodestone-runner --test fixtures_test -- --ignored real_claude_hello`.

## D13. Fantasque Sans Mono instead of Inter + JetBrains Mono
The spec names Inter for UI text and JetBrains Mono for code. The user asked for Fantasque Sans Mono everywhere, so both `--font-sans` and `--font-mono` point to it. The four TTFs (regular, italic, bold, bold italic; SIL OFL 1.1, licence alongside) are bundled in `app/ui/src/assets/fonts/fantasque/`, so the app looks the same on every OS and needs no network. Fantasque has no medium or semibold, so the UI uses regular and bold only (`font-bold`). The `@fontsource-variable/*` packages were removed.

## D14. Visual language ("mission control")
- Layered graphite: `bg` → `surface` (sidebar, cards) → `raised` (dialogs) → `surface-2` (hover, tracks). Cards use hairline borders (`line`, white at 7 % alpha) with a soft top highlight instead of solid grey borders.
- One accent (iron blue), used for the active nav bar, focus rings, progress and primary buttons. A faint radial accent glow sits at the top of the main area.
- Status always shows as a coloured dot plus a word, never colour alone. Live statuses (running, planning, in progress, verifying) pulse.
- Small uppercase `.micro` labels with wide tracking for section titles and stat captions; tabular numbers for counts, tokens and cost.
- Project progress is a segmented bar (one segment per task, capped at 24).
- `faint` (#6b7380 dark) is for decoration only (icons and separators next to readable text). Every text colour meets WCAG AA on bg, surface and raised in both themes, and status colours also meet it on their own 10 % badge tint. Checked with a WCAG-luminance script.
- Motion is 150 ms ease-out on hover and focus, plus a skeleton shimmer and dialog pop-in. All of it is disabled under `prefers-reduced-motion`.

## D15. Mock IPC for the browser
`app/ui/src/mock/ipc.ts` implements every command in memory with `mockIPC(..., { shouldMockEvents: true })`. `main.tsx` loads it through a dynamic import only when `VITE_LODESTONE_MOCK=1` (`pnpm --filter @lodestone/ui dev:mock`), so production bundles don't contain it (checked: the built JS has no mock strings). It seeds three workspaces and ten projects across all statuses. `?mock=empty` starts with no data and `?mock=setup` simulates a missing `claude`. The mock answers with a 60 ms delay so loading states show, and returns the same structured `AppError` shapes as the backend. It refuses what the backend refuses, with the same codes; a unit test covers those rules. Nothing compares the two automatically, so a new backend rule must be added here too.

## D16. Playwright with project-local browsers
`@playwright/test` is a dev dependency of `app/ui`. Browsers are installed inside `node_modules` (`PLAYWRIGHT_BROWSERS_PATH=0 pnpm exec playwright install chromium`; the config sets the variable too), so nothing goes into the user's home. `playwright.config.ts` starts `dev:mock` itself. `e2e/screenshots.spec.ts` is a design-review helper, skipped unless `SHOTS=1`. It writes every screen at 1280×820 in both themes to `test-results/shots/`. The spec's smoke test (phase 12) goes in the same folder.

## D17. The design of version 1
- It replaces the "mission control" look of D14: warm graphite with about 10:1 text contrast, statuses with a glyph and a
  word, and tables and hairlines instead of cards. D14's rules on AA contrast, status words and reduced motion still hold.
- No screen shows a feature that does not work.

## D18. The design system in the app
- `app/ui/src/styles/` holds `tokens.css` (every colour, both themes, type scale, radii) and `components.css`
  (status glyphs, tables, logs, diff, tape, frame). Both come from the design almost unchanged.
- Dark `--fg3` and `--skipped` moved from `#99968d` to `#9c9990`: the old value was 4.40:1 on `--sel`. `tokens.test.ts`
  reads the real stylesheet and checks every text colour on every background in both themes, so a colour change that
  breaks AA fails the tests.
- The components in `app/ui/src/components/` are typed function components. `StatusLabel` and `StatusDot` take the
  backend's `TaskStatus` and `ProjectStatus` directly, so there is no second status vocabulary in the UI.
- The frame (`src/frame/`) is a layout route: sidebar and top bar around an `<Outlet>`. The sidebar lists only built
  sections; each phase adds its own. Controls whose feature is not built yet (search, Pause all) are disabled.
- The last workspace is kept in `localStorage`, not in the database: it is a per-window convenience, and losing it
  only means the app opens on the first workspace.
- React, React DOM and the router build into their own chunk, so each file stays under Vite's 500 kB warning.

## D19. The screens
- Screens use only existing commands. Workspace totals are added up in the UI from each workspace's project list; a
  summary command can replace that if someone has many workspaces.
- `describeActivity` follows the kinds in the store's `event_kinds`. The mock writes the same kinds and payloads.
- Deleting asks for the name, for projects as for workspaces: it removes history that cannot be brought back.
- Queries and mutations run with `networkMode: "always"`: the backend is local, so being offline must not pause them.
- Paths are shortened with the real home folder from Tauri, never by guessing, and the whole path is in the tooltip.
- Copied diagnostics have the home folder replaced by `~`, so a pasted bug report does not name the user.
- The mock returns copies, as real IPC does. A shared object hid a theme change from the query cache.

## D20. What a review of the first screens changed
- **A run leaves nothing behind.** When Claude Code exits, is cancelled, or stays 10 s after its result, its whole
  process group is killed. A dev server that a task starts therefore ends with the task.
- **Quitting ends every run.** `ActiveRuns` in the app state holds the canceller of each run. A run id is used once at
  a time and may hold only letters, digits and `-`, because it becomes a file name.
- **One folder, one project,** in all workspaces: two projects would share branches and worktrees. The folder is
  resolved first (links, `..`, a slash at the end), so one folder has one spelling.
- **A chosen `claude` path is the only one tried.** If it is gone, the app says so instead of running another program.
- **Backups:** one a day, and one before an update changes the database (`before-update-<version>.db`, kept). A backup
  gets its final name only when it is complete. If the copy before an update fails, the update does not run.
- **If the database cannot be opened,** a system message gives the reason and where the backups are. The window is
  made in code (`"create": false`), so it never opens without a database.
- Names have at most 120 characters. Project settings are checked in the domain before they are saved.
- The design system keeps its parts that later phases use (`Drawer`, `DiffView`, `Switch`, `Tape` and their styles),
  although no screen uses them yet. Other unused code was removed.

## D21. Task keys
- A task key is the project's prefix and the task's number: `BIL-32`.
- The prefix is made from the project's name (`billing-api` → `BIL`), is unique in its workspace, and can be edited.
- Numbers count up per project and are never reused, not even after a task is deleted (`projects.next_task_number`).
- A prefix has 2 to 8 letters or digits. When the first choice is taken, a number follows (`BIL2`). A name without
  enough Latin letters gives `TASK`.
- A key is never stored as text. The view `task_keys` puts it together, so a new prefix also renames old tasks and
  their activity. Nothing outside the database may use a key as an id.
- Projects from before this get their prefix when the database is opened, right after the migration: the rule is in
  Rust (`lodestone_domain::keys`), not in SQL.

## D22. The plan format
- **One source.** The JSON Schemas are made from the Rust types in `lodestone_domain::plan` with `schemars`, behind the
  domain feature `schema`. The doc comments on the types are the descriptions the model reads. `schemars` is
  on 1, and Tauri brings in 0.8 beside it. `schemas_test.rs` holds every schema against a kept one, so a newer version
  cannot change what Claude Code gets.
- **The schema fixes the shape, the checks hold the rules.** Limits such as "1 to 5 reasons" are in the descriptions and
  in `plan::check`, not in the schema. References and formats such as `int64` are left out, because strict validators
  can refuse them.
- **Every problem at once.** A check returns the whole list, because a wrong answer is asked again only once.
- Tasks in a plan have their own ids (`T1`). They become real tasks with keys (D21) only when the plan is approved.
- The number of tasks must fit the size: small 1, medium 3 to 8, large at least 1.
- A milestone's estimate is exactly the sum of its tasks, and the plan's the sum of its milestones. A wrong sum often
  means a forgotten task.
- The size answer has an estimate for each size, as the design shows, and a bigger size never costs less.
- A scope that covers the whole project (`**`) is refused: it would switch off the scope check. Paths are relative, use
  `/` and never go up. Whether a glob is well formed is checked before a task starts, with the matcher that uses it.

## D23. Planning runs
- `lodestone_planner::run::Planner` sizes a request, asks questions or writes the roadmap. Each is a plan-mode run, so
  it cannot change files. The planner uses the runner and the store, so it now sits above them.
- **Asked again once, in a new run.** Only a wrong answer is asked again. The second prompt holds the first one, the
  wrong answer and every problem, so no session has to be kept on disk. A run that fails, reaches a limit or is
  cancelled is not repeated: the same would most likely happen again, and it costs tokens.
- **Every try is a row in `runs`,** with its usage, session and raw log in `runs/` of the data folder. A run whose
  answer was refused is stored as `failed` with the reasons, although Claude Code reported success.
- **Prompts** are in `prompts/` and built into the app. A user's own version is taken from `.lodestone/prompts/` in the
  project first, then from `prompts/` in the data folder. One with a missing or unknown placeholder is refused before
  any run starts. It can change what is asked, never the form of the answer or its checks.
- A value is put into a prompt as it is: braces in a request are never read as a placeholder.
- Turn limits are fixed: 20 to size, 40 for questions, 60 for a roadmap.

## D24. The request being planned
- **One request per project, kept in `plan_drafts`.** Sizing costs tokens, so the answer survives a restart. Sizing
  another request replaces it; a sizing that fails or is cancelled leaves the last one as it was.
- The answer and the size to plan for are kept apart. The user's choice never changes what Claude Code said.
- Sizing does not change the project's status: a running project may size its next request.
- **One planning run per project at a time.** Its id in `ActiveRuns` is `plan-<project>`. A cancel is remembered until
  the planning ends, so it also stops a second try that is only about to start. Deleting the project or its workspace
  cancels it too.
- Each try is sent to the window as `plan:try`, so the screen can say that Claude Code is asked again.
- The prompts tell the model that a session has used about 20,000 tokens before it reads a file, and that a reason has
  at most 12 words. This is not checked: a longer reason is still a right answer.

## D25. Questions before planning
- **Questions and answers are kept with the request,** as one JSON value in `plan_drafts`. Sizing another request, or
  sizing again, forgets them. Another size keeps them, because the request is the same.
- `NULL` means not asked yet; an empty list means nothing is unclear.
- **An answer is one of the options.** It is saved at the click. What is not answered stays unanswered in the database
  and gets the default only when the plan is written, so the screen can say what the user really chose.
- Asking is a run of its own, started by the user, and not a part of sizing: a small or medium request needs none.

## D26. The plan's documents and roadmap
- **The files count, the database remembers.** `RULES.md`, `PRD.md`, `ARCHITECTURE.md` and `roadmap.json` are in
  `.lodestone/docs/` of the project. Before Lodestone reads or writes one, a text it does not know becomes a version in
  the history. So nothing a person wrote is lost, in whatever program they wrote it.
- **A person's changes and a new plan.** The run that writes the documents gets the present ones and is told to keep
  what still holds. If a file changes during the run, the person's text stays and the new one is only in the history.
- **Saving needs the version that was edited.** If the file has a newer one, nothing is written until the user says so.
- Links are not followed, neither a folder nor a file, because a project could point them outside itself. A file is
  written next to the old one and renamed, so a crash leaves no half document.
- **Two runs: the three documents, then the roadmap.** The documents can be read while the roadmap is written, and the
  roadmap can be written again after an edit. `documents_at` and `roadmap_at` in `plan_drafts` say when each run began:
  a document that changed later is not in the roadmap. Another answer or request clears both.
- The roadmap is JSON, because its tasks become rows when the plan is approved. It is checked each time it is read.
- **Our own small Markdown reader** (`lib/markdown.ts`) shows headings, lists, code and tables. HTML stays text, links do
  not open and images do not load, so a document can do nothing in the app's window.

## D27. Approving a plan
- **All or nothing.** One transaction creates the milestones, the tasks and their dependencies, marks the documents as
  approved and notes the time in `plan_drafts.approved_at`. Two clicks give one plan.
- **What the user saw is what is approved.** The button sends the version of `roadmap.json` that was shown. The file is
  read and checked again; another version, a newer document or a wrong roadmap is refused.
- **An approved plan is closed.** Its size, answers and roadmap can no longer change, because its tasks exist. The
  documents can still be edited. The next request replaces it here, and its tasks go behind the ones that exist.
- The milestones of the approved plan are those with its `approved_at` as their `created_at`: one plan, one time.
- **Every size is approved.** A small or medium request goes from its size to its tasks, without questions and
  documents.
- A roadmap counts only for the size it was written for (`roadmap_size`). Going back to that size brings it back, so
  passing by another size costs nothing.
- Tasks start as `todo`, and the project keeps its status. The scheduler decides both.

## D28. What a review of planning changed
- **Planning loads none of a project's Claude Code settings** (`--setting-sources ""`). Hooks and `apiKeyHelper` in
  `.claude/settings.json` start programs, also in plan mode, so sizing a request in a stranger's repository ran its
  commands. `CLAUDE.md` is still read, as a file. The price: a project's own `deny` rules do not count while planning.
  A project needs the user's trust before anything of it runs.
- **Files in `.lodestone` are read with care** (`lodestone_planner::files`): no links, no devices, at most 1 MB. This
  now holds for a project's prompts too. A user's own prompts may be links.
- **One reader or writer of documents at a time,** so that a file and its version in the database change together.
- **A run counts only for what it was given.** When the request or an answer changed during it, its result is not taken
  as the plan. While a project is being planned, answers and size cannot be changed (code `busy`).
- **The roadmap is always the new one.** A `roadmap.json` changed during the run goes to the history, unlike a Markdown
  document, where the user's text stays (D26): an old roadmap must never be approved as the new plan.
- **A large plan needs its three documents,** for the roadmap and for approval. The `PRD.md` of an earlier request is
  not given to a small or medium one.
- **Titles and scopes are checked for what the work on a task does with them:** a title is one line of at most 100 characters; a
  path names something, is well formed, and never touches `.git` or `.lodestone`.
- **What is typed is kept on this computer** (`lodestone.planning` in the window's storage), so that closing the app
  loses nothing.

## D29. Read-only runs, and what one is doing
- **Planning no longer uses plan mode.** It allows some shell commands and writes a file to `~/.claude/plans`. A new
  `RunSpec` now has only the tools `Read`, `Glob` and `Grep`, and refuses everything else (`dontAsk`). So a run that only
  reads cannot start a program at all. The price: it cannot look at the git history.
- `Activity` in the runner says in a few words what Claude Code does now: a file name, a pattern, the start of a command.
  The planner passes on each change, and the window gets it as `plan:progress`.
- The time is counted in the window, from the click. A screen reader hears that the connection was lost, but not each
  second or each new try.

## D30. Git: a branch per plan, a worktree per task
*The rule about names, and that nothing is pushed, was replaced by D113.*
- **`lodestone-git` runs the `git` program** behind the trait `Vcs`. A `PlanBranch` can only be a name that starts with
  `lodestone/`, so the code has no way to write to another branch. Nothing in the crate pushes.
- **A worktree has no branch.** Its commit goes to the plan's branch with `git update-ref`, and only when the branch
  still ends where the task began. So the plan's branch never needs a checkout, and the person's folder, index and
  unsaved work are not touched. A plan starts from the last commit, without the work in progress.
- **When the branch moved on,** the commit is put on top of it in the worktree and must be checked again: two changes
  that pass alone can fail together. A conflict changes nothing.
- **A branch that somebody has checked out is not moved.** Their files would look changed. Lodestone asks them to switch.
- Lodestone's git commands ignore the repository's hooks, do not sign, and never ask for a password. The verifier does
  the checking.
- **What is left in a worktree is never thrown away:** before a worktree goes, its state is kept as a commit under
  `refs/lodestone/left/<task>/`.
- The project must be a whole repository with a commit. A folder inside a repository is refused, with the reason.
- **Scopes are matched in the domain** (`scope.rs`) with the `glob` crate, which was in the lock file already. Groups
  such as `{a,b}` are ours. A folder stands for everything in it, and `app/[id]` also means the folder with that name.
  `.git` and `.lodestone` are never in scope. The plan's checks now use the same reader, so a broken glob is refused
  before approval.

## D31. The verifier
- **Lodestone checks, not the session that did the work.** The order: scope, install, build, tests, lint, and last the
  review of the acceptance criteria. All problems of the commands and the scope are told at once. The review costs
  tokens, so it runs only when nothing else failed.
- **The project's commands are found from its files** (`detect.rs`); what the user chose in the project's settings wins,
  and an empty text there means "nothing to run". Yarn and Bun are not known yet. A project without commands is judged by
  scope and review alone, and the report says so.
- **The commands are looked up before the task starts, and run once then.** So a task cannot remove a check by deleting
  the file it was found in, and it is known what was broken before. An old lint failure is not held against the task. An
  old build or test failure is, but the report says that it is old.
- **A tool that is not installed is not a failure of the task** (`Unavailable`): another attempt would not help.
- One command may take 15 minutes. It runs in its own process group, which is ended with it (`run_shell`).
- **The reviewer only reads** (D29), loads no settings of the project, and must give a verdict and a reason for every
  criterion. A review that could not be made is an error, never a verdict.
- A lock file may change with its cause: `Cargo.lock` with a `Cargo.toml` of the task.
- `node_modules` and `__pycache__` are never committed, also when the project forgot to ignore them.

## D32. The task loop
- **One plan, one branch.** Its name is made at approval from the request and the end of an id
  (`lodestone/many-currencies-7k2q`) and is kept with the milestones. Tasks without a plan use `lodestone/tasks`.
- **What is no fault of the task does not count as an attempt:** not signed in, no connection, a missing tool, a problem
  with git, or "Stop". The task is ready again, with the reason. Running out of turns, a loop, and a refusal by the
  verifier count.
- **An attempt is a new session in the same folder,** with the first prompt, the work so far and every problem. A long
  session would carry its wrong turns along.
- **No change at all is not tried again.** The prompt asks Claude Code to change nothing when the task cannot be done
  inside its paths, and to say what is missing. The person reads that.
- **The summary is the end of the session,** not another run: it costs nothing more, and the session knows best what the
  next tasks must know. It becomes the text of the commit.
- When the plan's branch moved on, the two together are verified again, at most 5 times. A conflict needs a person.
- What the project's checks leave behind is taken away before the first attempt and after each check.
- **Trust is asked once per project,** before anything of it runs, and the question shows its commands, whether it has
  Claude Code settings, and which prompts it replaces. The backend refuses without it, not only the screen.
- **The session's limits are a guard against accidents, not a wall.** Its editing tools reach only the task's folder,
  and `git push`, `commit` and changes of branches are refused. A push to another computer also fails from a script. But
  with `Bash` it can do what the user can. That is why trust is asked.
- The verifier's report is kept with the run (`runs.report`), one for each attempt, for the task drawer.

## D33. The scheduler
- **What the user wants is the project's status in the database,** `running` or `paused`. The scheduler reads it before
  each start. Every command and every look happens under one lock, so "Resume" can never fall between the last look and
  the end of the work.
- **A task waits for more than its dependencies:** also for the earlier milestones of its plan, because real plans forget
  dependencies. And never do two tasks run whose scopes could meet (`Scope::overlaps`). When that is not certain, they
  count as meeting.
- **One at a time is the default.** 2 or 3 is the user's choice: it is faster, but uses the limits faster too.
- **What an error means:** a task that cannot start is `blocked`, and the others go on. Anything else that is not the
  task's fault (no sign-in, no connection, git) would meet every task, so it pauses the project, with the reason.
- **A task that needs a person does not stop the others.** The project pauses only when nothing else can start.
- **Pause lets running tasks finish;** their tokens are spent already. "Stop now" ends them.
- Worktrees are made, merged and removed one at a time for each project: git locks its own files.
- A small request runs without approval, but never without trust.

## D34. Recovery
- **A small shell watches each run.** It waits at a pipe that only Lodestone holds. However Lodestone ends, the system
  closes the pipe, and the shell ends the run's process group. No `unsafe`, no daemon, and nothing to clean up at the next
  start, when a process id could belong to something else already. A program that leaves its group on purpose is not
  found. Windows would need a job object.
- **The commit is noted before it goes to the branch.** So after a crash in between, git says whether the task is done:
  its commit is on a branch, or it is not. When git cannot say, a person decides.
- **Recovery runs before the window opens,** so nothing can start meanwhile. It starts nothing itself: the project is
  paused, because going on costs tokens.
- **An interrupted task starts again from nothing.** Half a change without the session that made it is hard to trust. The
  files are kept under `refs/lodestone/left/`.
- **One Lodestone for each data folder,** by a lock on a file: a second one would take the first one's work for left over.

## D35. Criteria that can be checked
- **A plan may only ask for what the verifier can see:** the changed files, and the project's usual build, tests and lint.
  The first real plan also asked for another build option and a build of the documentation. The reviewer rightly refused
  what nobody had shown, and a second attempt could not help.
- **The reviewer stays strict.** Running commands that a criterion names was not chosen: they are text of a model, and the
  project's own commands are what the user has seen and trusts.

## D36. The board
- **The list that can be sorted is our own** (`SortableList`, about 150 lines), not a library: one
  vertical list needs little, and there is one dependency less. Alt and an arrow key move a row, without a mode that
  must be entered and left.
- **Tasks that change places share the places they have together.** So a task that started meanwhile, and is not on the
  list any more, keeps its own.

## D37. What a person looks at and decides
- **The diff of a task that runs** is made with a copy of the index. So looking never changes what the verifier sees, and
  never meets git's lock.
- **The log is read from its file**, from the place the last page ended. No event for each line: a log that nobody looks at
  costs nothing. A long one is read from half a megabyte before its end.
- **The person's words are part of the task in the prompt**, not a new place in the template. So a project's own templates
  get them too. They stay until the next "Try again".
- **"Mark done" takes the work as it is in the folder**, also what the person changed there by hand. It goes the same way as
  a checked commit: only to the plan's branch, and never over a conflict.
- **Decisions and tasks share one lock for the repository.** Before, each start of a project had its own.
- **A decision starts nothing in a paused project.** It only takes away "BIL-49 needs you" when that is not true any more.

## D38. What runs, for a whole workspace
- **One command, `work_now`, answers for Home, Live, the sidebar and the top bar.** It is read again when work changes, and
  every 3 seconds while something runs, for the tokens.
- **A run's usage is written while it goes on,** the newest totals only.

## D39. What a review of the work on tasks changed
- **A task's folder is named by the task's id**, not its key: the key changes with the prefix (D21). Each worktree
  remembers its base in a ref of its own (`refs/worktree/lodestone-base`), so a deleted plan branch loses no work.
- **What was collected is what is committed.** The collected files are kept as a tree (`refs/worktree/lodestone-collected`).
  A check that runs `git add` can no longer add to the commit.
- **The checks run without what git ignores,** when the session made it: the commit does not have it either. What was there
  before the session, such as a build folder, stays.
- **Lint and build are looked at before every task,** also on a commit of Lodestone. Only the tests are skipped there. So an
  old lint failure is never held against the next task. After "Mark done" the tests are looked at too.
- **Work that passed but cannot go to the branch waits for "Mark done"** (a checked out branch, or a conflict). It is
  not done again.
- **A project whose build or tests need submodules is refused** before tokens are spent. Filling them would need the network
  or a change of the person's settings.
- **`git stash`, `tag` and `worktree` are forbidden for a session** too: all worktrees share them with the person's folder.
  The addresses of the repository's own remotes are blocked for pushes one by one, also for the project's commands. This is
  still a guard against accidents, not a wall (D32).
- **Patches do not follow the repository's attributes** or the person's diff settings: they could hide a change from the
  reviewer.
- **"Waits for approval" is read from the plan,** not from the project's status, which nothing sets. A completed project
  is a draft again when its next plan is approved.
- **A read that fails does not take away what is on the screen.** An error shows only when there is nothing to show.

## D40. The repo map
- **The files come from the commit a task starts from** (`git ls-tree`, `git cat-file`), not from the folder. So
  `.gitignore` counts without reading it, unsaved work is not in it, and no link can lead out of the project.
- **Tree-sitter reads what a file declares:** names and signatures of Rust, TypeScript, JavaScript, Python, Java and Go.
  Every value is left out, wherever it stands: one could be a password. A declaration with a mistake in it is left out
  whole. All grammars have the MIT licence.
- **A file cannot take the app with it:** the parser stops when it does more work than the length of the file explains, and
  after 1 second. A small file made for that took 35 GB before.
- **Files that may hold secrets are left out by their name** (`.env*`, keys, certificates, `secrets.yaml`, and copies of them
  such as `server.key.bak`), also when the plan names them. In doubt a file is left out: that costs little.
- **The closest files come first:** those the plan names, those in scope, those in the same folders, then the rest with
  their names only. Every close file is named before the first one is shown in detail.
- **What a file is for, in one line:** its own opening comment, or the title of a Markdown file. Only when 5 or
  more files on the map have none, a cheap model is asked once, **with what each file declares and never with what is in
  it**. It has no tools. So files of other languages, and data files, have only their name on the map. The lines are kept
  by git's name for the content, so a content that was seen is not asked about again, also after a move or on another
  branch. With fewer changed files, their old line stays: another run costs more than it is worth.
- After a question without a useful answer, nobody is asked again about that project for an hour, or until its work is
  started again.
- A project's work never waits for these lines: when nobody can answer, the map goes without them.
- Tokens are estimated: one for four characters. The exact number needs the network.

## D41. The context packet
- **A fixed order:** rules (up to 1,500 tokens), architecture (up to 800), the task, what the tasks it depends on did (up
  to 1,500 together), the map (up to 2,000), and after a refused attempt what was wrong (up to 4,000). What is the same for
  every task of a project comes first, so Claude Code can take it from its cache.
- **What is too long is cut after a whole line,** or after a word when the line is long, and the prompt says so. From long problems the middle goes: programs
  say at the end what went wrong. The task itself is never cut.
- **The packet is kept with its run, word for word** (`run_packets`), before the session starts. So what the user reads
  later is what was sent, not a new guess. The size of each part is an estimate; together they are the whole prompt.
- `task.md` has a placeholder for each part instead of `background`. A project's own version that still says `background`
  is refused with the reason.
- **A file that may hold secrets is not named either** when the plan tells the session to read it first.
- **Secrets that a program prints** are hidden before its output is kept or sent: passwords in addresses, private keys, keys
  of well-known services, and `..._PASSWORD=...`. A password in an ordinary sentence cannot be told from other words.

## D42. What budgets count
- **Four limits, in tokens:** a day (everything on this computer, because all workspaces share one Claude account), a
  workspace and a project for a calendar month, and each task of a project. None is set at the start. The one that is used
  the most decides. A limit in dollars was in the first schema and is gone: nothing showed or used it, and with a
  subscription the cost is only a comparison.
- **One set of thresholds for all limits** (70, 90, 100 %), an app setting. Different ones for each limit would be hard to
  keep in mind. `tasks.token_budget` is gone too: a task's limit belongs to its project.
- **Percentages are whole and rounded down,** so what the screen shows and what happens can never differ: 89.9 % is shown
  as 89 % and does not pause.
- **Cache reads count with the project's weight** (D9). The view `spent` is the one place in SQL that does this.
- **A run counts for the day it started,** by the user's clock. One that goes on after midnight still counts for the day
  before. That can be several sessions, when tasks run side by side, and none of them counts for the new day.
- **What a deleted project used stays** in `deleted_usage`, without its name: the tokens are spent all the same, and a limit
  must not grow by deleting.
- The small test run on the Debug screen is not counted: it belongs to no project.

## D43. What happens at a limit
- **One gate for every run:** `run_recorded`, which each run of Claude Code for a project goes through. It asks before the
  start, and again each time the run's usage grows. So several runs at once count together.
- **From 70 % a new run gets the next cheaper model** (`fable`, `opus`, `sonnet`, `haiku`), also when a task names its own.
  A model that Lodestone does not know stays. The user can turn this off. The activity says it for each run.
- **From 90 % nothing new starts, and what runs goes on.** The review of work that is done may still start until 100 %:
  the expensive part is paid for already. A new attempt may not.
- **At 100 % sessions are stopped.** Claude Code reports its usage message by message, so a run can pass the limit by one
  message. One that was done at that moment keeps its result.
- **A limit of the day, the workspace or the project pauses the project;** the stopped task is ready again. A task's own
  limit is only about that task: it needs a person, and the others go on.
- **Work that is there but cannot be reviewed waits for the person** and is not thrown away. "Try again" goes on with the
  checks and the review, in the same folder, and pays for no second session. With words from the person it starts from
  nothing, because they want something else. "Mark done" takes it as it is.
- **An attempt after a pause knows what was wrong with the one before:** the report of that run is in the database.
- **A task's own limit is asked before its folder is made,** so a project is not built for nothing.
- **When a session ends at a limit, the budget is asked again** before the project is paused. The user may have raised the
  limit in the seconds in which the session ended.
- **Nothing goes on by itself on the next day.** The user presses "Resume": going on costs tokens (as in D34). While the
  limit is reached, "Resume" is refused with the reason.
- **A run is recorded with the model that answered,** when that is another one than was asked for. With several, the one with
  the most tokens.
- **The check before approval counts the project's open tasks too** (their estimate, less what they used). What other
  projects plan is not counted: nobody knows when they go on.

## D44. The guard of a session
- **Claude Code asks `lodestone-hook` before each change, before each command, and before it ends.** The rules are pure
  code in `lodestone-guard`. Checked with 2.1.355: a refusal holds in every mode, also in `bypassPermissions`.
- **Nothing is written into the project.** The hooks are given to one session with `--settings`. The roadmap wanted them
  merged into `.claude/settings.json`: in a worktree that would be a change of the task, and in the user's folder it would
  watch the user's own sessions too. Merging that file belongs to the library.
- **The hook reads one small file, not the database:** the session's folder, paths and blocked commands. It is written
  before the session and removed after it. An answer takes a few milliseconds.
- **Without an answer nothing goes ahead.** Claude Code lets a call through when a hook fails, unless the hook ends with
  code 2 or has `onFailure: "block"`; ours has both. When the program is missing, no task starts. And
  `"disableAllHooks": false` is set, because a project's own `true` would turn the guard off (tried).
- **Three answers for a command:** fine; never (what belongs to Lodestone in git, other users' rights, publishing, another
  `claude`, the user's own folder); and only the user can know (other computers, installing for the whole computer,
  changes outside the folder, running what was just downloaded). Commands are read inside `sh -c`, `$(...)` and `xargs` too.
- **Before a session ends** it is told once which files it changed outside its paths. That is cheaper than a new attempt.
- It stays a guard against accidents, not a wall (D32): a script of the project can do anything.

## D45. Lodestone's tools for a session
- **An MCP server on stdio, one for each session.** It opens the app's database, finds the session's run by its task, and ends
  with the session. It never changes the schema.
- **The protocol is our own code, not `rmcp`.** The roadmap named that library. A server with a few tools needs four messages,
  about 100 lines, and starts at once. The network was also down that day, so the library could not be tried. If we ever need
  more of the protocol, it can be exchanged inside `rpc.rs`.
- **When to use a tool is said by the server itself** (its `instructions` and the descriptions), not in `task.md`. So a
  project's own prompt keeps working.
- `alwaysLoad` is set: otherwise the tools must be searched for, and a session has no tool for that.
- **A reported blocker ends the attempts:** the task needs a person, with the session's words as the reason, whatever it
  changed. Only what this run said counts, so "Try again" starts free.
- **Decisions and notes reach later sessions only when they ask** (`get_context`). A list that grows would push more
  important things out of the packet. Secrets in them are hidden, as in logs.

## D46. A session asks the user
- **What only the user can judge waits for "Allow once" or "Deny".** The guard answers "ask", and Claude Code then calls our
  `permission` tool (`--permission-prompt-tool`). The tool writes the question into the database and waits for the answer.
  Tried with 2.1.355: that works in every mode, and the session's other tools answer meanwhile.
- **After 20 minutes without an answer it is a no,** and the session goes on without it. Claude Code itself gives up on a
  silent server after 30 minutes. A session that waits uses no tokens, but its task holds up others.
- **When something goes wrong, the answer is no.** What is never allowed is not asked, also when Claude Code asks for it. A
  command that is too long to read is refused.
- **The user sees the whole command:** hidden characters are written out, and secrets are masked.
- **An answer counts once and for one command.** "Always allow" is left out: a list that grows without being looked at is
  what the guard is there to prevent. A question ends with its run, so nothing has to be cleaned up.
- With `full_autonomy` nothing is asked. The computer's temporary folder is free to write to, so that is not asked either.

## D47. A session that leaves its task
- **After every 15 tools (`drift_check_every`, 0 turns it off) Lodestone looks at the last steps.** When one of them changed
  a file of the task, that is work, and nothing is asked. So most sessions never pay for a check.
- **Otherwise a small model says whether the steps are about the task.** It has no tools and sees only the task and the steps,
  short and without secrets. It is a recorded run ("Focus check"), so it counts against the budget. When it cannot answer,
  or the budget does not allow it, the session goes on: it is a help, not a gate.
- **The first time the session is told, the second time in a row it is stopped.** The message goes through our hook after its next
  tool, so nothing is interrupted. A stopped session is a refused attempt: the next one is told why.
- **Reading and testing are not drift.** When the model is not sure, it says that all is well: stopping good work costs more
  than a few wasted steps, and there is a limit of turns too.

## D48. What a review of the guard changed
- **Where a command works counts, not only what it writes.** In the user's own folder only programs that read may run, also
  through `git -C`, `--prefix`, `cd`, `pushd` or `find -exec`. A `cd` inside brackets ends with them.
- **What git shares may be read:** `git branch --show-current`, `git remote -v`, `git config --get` and the like. Changing
  it stays refused.
- **Running what was just downloaded is asked about when it is one command:** `bash <(curl ...)`, `sh -c "$(curl ...)"`, through
  `tee`, or a file loaded and then run. Loaded in one command and run in the next one, it is not noticed.
- **Each "no" names its command.** Before, three times "no" was the same error three times, and the session was stopped for
  going in circles.
- **A question ends when nobody waits for it.** An answer that comes too late says so.
- **One question at a time for a task,** and its buttons do nothing for the first 0.6 seconds. A double click must not allow a
  command that nobody has read.
- **A session is stopped for leaving its task only after it has read the message,** and a reported blocker counts however the
  session ended.

## D49. How a running session is steered
Tried with the real Claude Code 2.1.356, in temporary folders:
- **A message to a running session goes in on stdin** (`--input-format stream-json`). The session reads it right after the tool
  that runs now. `--replay-user-messages` says when: it repeats the message with its `uuid`. One that comes in the last moment
  gets a round of its own, with a second `result`. Each `result` has the tokens of its own round, but the cost of all of them.
- **A session is stopped between two steps** with a `control_request` of the subtype `interrupt`. It answers with a `result` that
  has the tokens and the cost, which a killed one does not have. Messages that still wait would start a new round, also when
  stdin is closed. So Lodestone ends the program then, and keeps those messages itself.
- **`--resume` goes on with a session** after an interrupt, after it was killed, and from another folder. It knows everything it did.
  The cost it reports includes the parts before, so those are taken off. It works only when the session is kept on disk, so
  sessions that work on a task are. Claude Code keeps them in its own folder, and removes them after 30 days.
- With `--fork-session` the same session goes on as a copy. That is for "fork from here".

Decided for the user:
- **"Pause" lets the step that runs finish,** then the session stops and uses nothing. "Resume" goes on with the same session, also
  after Lodestone was closed.
- **"Pause all" pauses every task that runs after its step, and starts no new one.** "Resume all" goes on with what it paused.

## D50. Messages to a session
- **A message is kept first, then sent.** So none is lost when a session ends in that moment: the same session goes on once more
  and reads it before its work is checked.
- **Every new attempt is told all of them again,** because it knows nothing of the one before. The reviewer and the check
  whether a session left its task know what a session has read: what the user asked for is part of the task.
- **When the user tries a task again, the messages become part of the feedback,** before the new words. The newest words count.
- **While the work is checked nobody reads messages,** so none can be sent then.
- Each message has its own random name for Claude Code. It joins the texts of messages that it reads together, so only the name
  says which ones it has read.

## D51. A paused task
- **"Paused" is a status of its own.** The task keeps its folder and its session, also when Lodestone is closed. It does not count as
  an attempt and it frees its place, but no other task may change its files meanwhile.
- **A pause waits for the step that runs.** While the project is prepared or the work is checked, that ends first, and then no new
  session starts. Work that is done by then is checked and committed as usual.
- **Resuming goes on with the same session in the same folder.** It is told to go on with the task, and then what the user said
  meanwhile. When the session is gone (Claude Code keeps it 30 days), that try fails, and the next one starts afresh.
- **A task that is resumed starts its project too.** "Resume project" goes on with paused tasks only when nothing else can start:
  otherwise the user paused just that one, and it stays paused.
- A task over its own budget stays paused, and says why. It can go on when the limit is raised.
- A paused task can be skipped, or marked as done with what it did so far.

## D52. "Pause all" and cancel
- **"Pause all" is for all workspaces,** because one daily budget counts for all. Projects that run are paused, and each task
  after its step. Work that is being checked is finished.
- **"Resume all" goes on only with what it paused.** Projects and tasks remember why they were paused, also when Lodestone is
  closed. A task that the user paused alone stays paused. Resuming one of the projects by itself goes on with its tasks too.
- **Planning is not paused.** Its runs are short and have their own "Stop".
- **"Cancel" ends a session at once,** also in the middle of a step. The task needs a person then, with what they said as the reason.
  Its folder stays. A reason is not required, but it is asked for: the next try reads it.
- A task that is finished in the moment it is cancelled stays done: its commit is on the branch already.

## D53. Checkpoints
- **A checkpoint is a commit on no branch,** made with a copy of the index, as the diff of a running task is (D37). Its parent is the
  commit the task began from. Its name is under `refs/worktree/`, so it lives as long as the task's folder and goes with it.
- **The names have a log (`--create-reflog`).** Without it, `git gc` in the user's own folder throws away what only another worktree
  names. A test proves it.
- **They are taken after each tool that can change files,** also a command, a failed tool and a subagent's, and only when something
  changed. The session never waits for one and never fails because of one.
- **Only while no such tool runs.** The next one can begin 11 ms after a result (measured), and then the files would be half of the
  one and half of the other. So steps that follow each other at once share a checkpoint, and it names all their files. The last change of a
  session is always kept, also when it was cancelled in the middle of a tool.
- **Each knows the line of the session it belongs to,** so a session can go on from exactly there.
- What git ignores, installed packages and repositories inside the project are not in a checkpoint.

## D54. Going back to a checkpoint
Tried first with the real Claude Code 2.1.356, in temporary projects.
- **A session does not notice that its files changed.** After `--resume` it edits from memory, and a `Write` brings undone work back. When
  it is told which files are older than it remembers, it reads them again and goes on well (3 of 3 tries). So Lodestone names them.
- **`--resume-session-at <uuid>` with `--fork-session` makes a copy that ends at a line.** The line is the `user` line with the result of the
  tool, of the session itself and not of a subagent. The option is hidden in Claude Code's help and can go away: then a new session
  starts on the same files. The same happens when Claude Code does not know the line or the session any more.
- **Three ways.** "Roll back files" pauses the task, and its session goes on when the user says so. "Fork" starts a copy that does not know
  what came later. "Retry" starts a new session, and the edited prompt becomes the task's description. The last two count attempts from 0.
- **Nothing is lost.** A running session is ended at once, and the files as they are then become a checkpoint too. When git does not have
  a checkpoint's files any more, nothing on disk changes.
- **It is written down before a file changes,** so that Lodestone finishes it after it was closed in the middle. It counts as pending until
  the next session uses its first tool. Until then an error or a restart keeps the folder.
- Files that are ignored in one state and not in the other are kept and come back on the way forward.
- A task that failed or needs a person can go back too. One that is done cannot: "Revert" does that.

## D55. Circles and subagents
- **What counts as the same error:** the same tool and the same telling line. It stops a session at 3 times for the same command or file,
  and at 6 for different ones, so that a command that is only worded differently does not hide a circle. An error without words counts
  only for the same command. Fewer failed tests than before is progress, and not the same.
- **Known limits:** six different missing files stop a session, because Claude Code's message does not name the file. A flaky test whose
  number of failures changes each time never does; the limits on turns and budget still hold.
- **"Roll back N steps"** goes to the last checkpoint before the error came first. It is kept in the event `run.circles`, after the last
  checkpoint of the run. When nothing changed since the error, there is only "Retry with feedback".
- **Each subagent counts for itself,** and what it does stands under the call that started it.
- **`CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` for every run:** by default subagents of Claude Code 2.1.356 work in the background, and the
  session says it is done while they still change files. Should one run there all the same, the session is not over before it ends.
- **Tokens and cost of subagents count.** The tokens at the end of a run left them out before, and the cost of a session that went on
  could be wrong. Both come from `model_usage_since_last_result` now.
- **Subagents stay off by default:** `Agent` is not in a project's allowed tools.
- The error of a run is stored without secrets: it can repeat what a program printed.

## D56. What a review of steering a session changed
- **How a task goes on is in the database** (`task_resumes`, beside `task_returns`) until the next session uses its first tool. Before,
  a restart while the project was prepared, or a pause while the work was checked, threw the work away.
- **The check begins in one write, only when every message was read.** Otherwise the same session goes on once more. When it leaves the
  same message unread five times, a person is asked and the folder stays.
- **A success ends the count of errors it put right** (D55): the same command or file, and for differently worded commands the same
  program. An edit or `ls` puts nothing right, so a real circle still stops at 3.
- **Going back keeps ignored files that are in its way.** It is refused when a repository of its own is in the way.
- **More git settings of the user do not count:** following submodules, `core.safecrlf`, split index, and a sparse checkout except when a
  folder is made.
- **"Try again" for a task that waits to go on** keeps its place. The words come to its session as a message.
- **A cancelled task says "Cancelling" until its session has ended.** Half-written messages and prompts are kept while the app is open.
- "Pause all" also works for a task that goes on in a project that was paused.

## D57. How Claude Code reads its files
Checked in its documentation, and with 2.1.356 in temporary projects. A small local server stood in for the model, so that everything a session
is given could be read. Eight times two rules disagreed for the real model.
- **Rules (`.claude/rules/**/*.md`) are read in the order the disk lists them,** after `CLAUDE.md`. No name and no number changes that. `paths` is the
  only field that counts, and the model never sees the fields. So the design's `priority: 80` in a rule would do nothing.
- **The order is therefore a text of its own,** `.claude/rules/lodestone-order.md`. Without it, rules that disagree are a matter of luck. With it,
  `sonnet` followed the order 6 times of 6, and `haiku` 4 of 6.
- **`AGENTS.md` is read only when there is no `CLAUDE.md`, `.claude/CLAUDE.md` or `CLAUDE.local.md`.** Rules do not count. So Lodestone keeps the order out of
  `CLAUDE.md`, and a new `CLAUDE.md` next to an `AGENTS.md` must begin with `@AGENTS.md`: otherwise the project loses what it had.
- **A rule with `paths` comes when the session reads, writes or shows (`cat`) a file that matches,** also a new file, but not for a search. `["**"]` counts as no
  paths.
- **`paths` are read like lines of a `.gitignore`:** capitals do not matter, `*.java` is any folder, `gen/**` is every folder named `gen`, and `[id]` is
  one of two letters. `./src/**` never matches. `!` does not take a folder out again. Lodestone cleans up the first and refuses the second.
- **A rule whose fields cannot be read is skipped without a word.** Lodestone writes every value in quotes.
- **A comment on lines of its own is not given to the model** in `CLAUDE.md` and rules. So marks around Lodestone's part of a file cost nothing.
- **Agents** need `name` and `description`, or they are skipped. The project's wins over the user's. An empty list of tools means all of them.
- **Skills and commands** share their names, and a skill wins over a command. A skill's folder is its name; a user's own skill wins over the project's.
  `commands/db/migrate.md` is `/db:migrate`.
- **Settings:** hooks of all files run, and the same command runs once. A wrong hook is skipped alone, but a file that is not JSON is skipped whole.
- **`.mcp.json`:** servers are used without a question with `-p`. Lodestone's own sessions do not read it (`--strict-mcp-config`).
- **A task works in a copy of the last commit,** so files that Lodestone writes into a project reach its tasks only when they are committed.

## D58. The library in the store
- **An item is one row with a body by its kind,** kept as JSON. Its name and body have versions; who uses it and whether it is on do not. Saving
  over a newer version is refused.
- **An override points at the item it replaces,** and keeps its name, also when that one is renamed. So both are always one file. When the original
  is deleted, the override stays as the project's own item: somebody wrote it for that project.
- **An override counts also when the original is off,** or not used by that project. One that is off switches the item off there.
- **Two items that would be one file are refused when they are saved,** also between the workspace and any of its projects. A skill and a command count
  as one, because Claude Code calls both by one name.
- **"Used by" is every project, or a list.** When the last project of a list is deleted, nobody uses the item. It must not reach all of them then.
- **What Claude Code would skip without a word is refused with the reason:** an agent without a description, a path with `!`, a wrong name.
- **The sources are ordered first, then the priority counts among rules of one sort.** The design says both "workspace rules win over scoped rules" and
  "the higher priority wins", and only one can come first. Only rules have a priority.
- **Requests are texts in the `.http` format,** which has its own variables. So an environment needs no field of its own.

## D59. From items to files
- **`lodestone-library` makes the files in memory only:** the same items always give the same files. It says for each whether Lodestone owns the whole file,
  a part of it (`CLAUDE.md`, `AGENTS.md`), or values in it (`.claude/settings.json`, `.mcp.json`). The crate was the empty `lodestone-skills`.
- **Lodestone writes two rules of its own.** `lodestone-order.md` has the order of the sources and the priorities. `lodestone-lookup.md` names the documents,
  templates and requests, which a session opens when it needs them. Otherwise it would not know of them.
- **The numbers work:** with two rules that disagree and the text that Lodestone writes, `sonnet` and `haiku` followed the higher number 12 times of 12.
- **`CLAUDE.md` and `AGENTS.md` have no number.** They stand behind the rules for the whole project.
- **A rule for `**/*` is written without paths,** so that it is there from the start, not only after the first file. `app/[id]/**` is written in two
  ways, because Claude Code reads `[id]` as a set of letters.
- **Templates and requests go to `.claude/templates` and `.claude/requests`,** which Claude Code does not read by itself. A document goes where the user says.
- **An item with a secret does not become a file,** because these files are committed. `${NAME}` is fine. The same check runs before saving.
- **An item with the name of something built in, such as `/verify`, replaces it** in Claude Code. That is the user's choice.

## D60. The library in a project's folder
- **Three texts decide about each file:** what Lodestone wrote there last, what stands there now, and what the library says. Only what Lodestone
  wrote, and nobody changed since, is changed or taken away. Anything else stays until the user says "replace" for that file.
- **The database keeps only Lodestone's own part of a file** (`library_files`). The user's files can hold secrets, so the copies made before writing
  stand in the project, in `.lodestone/backups/<time>/`. That folder has a `.gitignore` of its own, and a copy keeps who may read it.
- **What is there already and says the same counts as Lodestone's.** So a project that another computer applied, or that was imported, goes on being
  updated.
- **`CLAUDE.md` and `AGENTS.md` get one block between two comments** at the end. When the comments are not one pair, the file is left alone.
- **JSON files are changed in place, not written anew:** the user's order, spaces and numbers stay. A hook has no name, so one with the same command
  counts as the same hook, changed by hand. It is never doubled.
- **Nothing is written that the user has not seen:** the look has a stamp, and another folder or library has another one. When one file fails, all
  get their old text again. The last time can be undone, but a file that changed since stays.
- **A change by hand goes into the library, or into a version for this project,** when it is in the text of one item. The fields at the top and values in JSON
  cannot be taken over.
- **No link is followed,** also not one inside the project. The user is told.
- **Tasks see only what is committed,** so the files that are not are named, also when git ignores them. The commit is read without asking git for the
  state of the folder: that could start programs that a stranger's repository names.
- **Lodestone's own sessions get the library's MCP servers** with `--mcp-config`, at once and without a commit. They still do not read `.mcp.json`. That
  file can be from a stranger, the library is the user's own. Their tools are asked about like commands. Claude Code fills in `${NAME}` there too
  (measured with 2.1.356).
- `lodestone-files` is a crate of its own now: the planner had the careful reading, and the library needs it too.

## D61. The Library screen
- **Which rules reach a file is worked out as Claude Code does it** (`rule_covers`), not with the scope of a task. 27 patterns against 29 paths were
  measured with 2.1.356 and are a fixture of the test.
- **"Effective instructions" says what a session gets once the library is applied:** the rules that match, `CLAUDE.md` and `AGENTS.md` with the project's own lines, and
  what Lodestone writes itself. What somebody changed by hand is shown as it is. The user's own `~/.claude` is not read, and the screen says so.
- **A secret is refused before it is saved,** with the place where it stands. It is not masked: the text would be wrong without a word.
- **A hook's known failures are a field of the hook.** They become `.claude/hooks/<name>-known-failures.txt`, and the command must read that file.
  Lodestone cannot know how a test tool skips a test.
- **What is typed is kept until it is saved or discarded,** also while another item is open, but not after the app closes. Saving over a newer version is refused.
- **Saving does not write into projects.** Applying is always its own step, with the changes to look at first.
- **Switching an item off in a project makes a version for that project** that is off. The item of the workspace stays as it is.
- **Reverting a file asks once more in the same button,** and keeps a copy.

## D62. Skills with files and tags
- **A skill is one item with all of its files:** `SKILL.md`, and texts beside it, such as scripts. A version keeps all of them. Pictures and other files that
  are no text cannot be in it. The tables `skills` and `project_skills` are gone.
- **A skill without tags is written into the projects,** like every other item. **One with tags is not: a task with one of its tags gets it by itself,**
  at once and without a commit. A task works in a copy of the last commit, so a file that Lodestone writes at that moment would end in the task's own change.
- **Such skills are a plugin for one session** (`--plugin-dir`, measured with 2.1.356): Claude Code calls them `lodestone:<name>`. The folder stands beside
  the logs, has one name for each task, because a session that goes on looks for the files where they were, and goes when the session ends.
- **A session gets the tool `Skill` when the library has a skill or a command for it.** Before, no task could use one: the tool was not in the list.
- **The plan is told which tags skills wait for,** so that tasks get them. Tags are compared in small letters.
- **A hook can bring its scripts along.** They go to `.claude/hooks`, and hooks can share one that says the same.

## D63. Where items come from
- **One way for everything:** a source is read into memory, the user sees each item beside the library, and only then something is taken. An update is
  the same look again. A source is a folder, a git address, or Lodestone itself, which brings five skills. Nothing is there until the user takes it.
- **Three texts tell whose change is new,** as in D60: what the source said when the item was taken, what it says now, and what the library says. An item
  that only the source changed is chosen beforehand. One that the user changed is not.
- **What is taken is what was seen.** The app keeps the last five looks in memory and does not read again. When the library changed since, nothing is
  taken. All items are taken in one step, or none.
- **Items that start a program are not chosen beforehand when they come from git,** and the screen shows the command and the scripts. Documents are never
  chosen beforehand.
- **An item with a secret is refused,** and its text does not reach the screen.
- **Reading is careful:** only known folders, no links, no program of the source is started, and limits for number and size. What is left out is named:
  pictures, unknown fields, settings that are not hooks. A hook that would do something else without one of its fields is left out as a whole.
- **Git copies only the newest commit** into a temporary folder that is deleted after reading. `https`, `ssh` and `file` are allowed. `http`, helpers such as
  `ext::` and addresses with a password are refused. Submodules and large files (LFS) are not fetched, files
  above 1 MB are left out, and a repository above 200 MB is refused (D66). Nobody is asked for a password: git must be able
  to sign in by itself.
- **Claude Code's own files know no priority and no tags.** Those of the library stay when such a source is updated.
- **Removing a source deletes its items,** but not those that the user changed or renamed. An item that was there before the source comes back (D66).
- **A project that already says the same in `CLAUDE.md`** gets Lodestone's comments around these lines instead of the text twice. This is so for a project whose
  own file was taken into the library.

## D64. Packs
- **A pack is a folder, not one file.** The design showed a file with an ending of its own. A folder can be read, compared and kept in git, and importing
  from a git address works without another step. `pack.json` has everything about the items, and each text is a file beside it (`rules/`, `skills/`, …).
- **Nothing is lost on the way:** priorities, tags, scripts and which of them are programs come back as they were. A pack of a newer form is refused.
- **Before it is written, every text is looked through** for keys and passwords, values from the `.env` files at the top of the projects, private hostnames and
  addresses, and the user's own folder. The screen says what and where, never the value itself.
- **Hostnames are found where an address stands:** after `https://`, before a port, or after `git@`. `com.acme.internal` is a Java package, and
  `settings.local.json` a file. A name in an ordinary sentence is not found, and the documentation says so.
- **"Replace with placeholders" changes only the pack.** The export looks again itself, so nothing goes out when something changed in between.
- **Only a pack is written over,** after a second yes, and with a copy of each file that changes. Other files in that folder stay.
- **Documents are not chosen beforehand.** Items that are off, and those of one project, do not go into a pack.

## D65. Importing a setup at the first start
- **It is the same review as in "Sources & packs".** Setup only asks one thing more: which library gets the items. Without a workspace, it asks for the name
  of the first one.
- **A new workspace comes with its items or not at all.** When the items cannot be taken, the workspace is deleted again, so a failed import leaves nothing behind.
- **Only folders,** by choosing or by dropping one on the window. Git addresses and Lodestone's own skills are in the Library.
- **The step can always be left out,** and Setup can be opened again later for another folder.

## D66. What a review of the library changed
Two fresh reviewers tried to break the library and its screens. What they proved is fixed, and most of it has a test that failed before.
- **A secret is also found by its name:** a value that looks random, behind a name such as `password`, `token` or `Authorization`, in fields, headers, arguments and
  addresses. The values of `.env` files are read with comments, quotes and links.
- **What was there before a source comes back** when the source is removed. The store keeps the version that the source replaced.
- **An undo is all or nothing,** like applying. When one file cannot be put back, the others get back what they had.
- **A `CLAUDE.md` that begins with `@AGENTS.md` keeps that line,** so the project does not lose what it had.
- **A path cannot be a file and a folder at once,** and such items are refused before anything is written.
- **Git writes no file that was not measured first:** the sizes are asked before the files are written, and files that are too large are left out and counted.
- **Saving over a newer version shows the newest version** and what the user's text changes in it. "Keep mine" goes on from there. Nothing typed is lost.
- **A read or a list that fails keeps what was there on the screen,** and says that it is old.
- **Left as it is, on purpose:** of two headers with one name, only the last is kept.

## D67. What goes into the Inbox
- **A drop is text, files, or a folder, kept as parts in the database:** a text, or the bytes of a picture or a PDF. The first bytes of a file say what it
  is, not its name. Anything else is refused by name. The parts are deleted when every proposal is decided, so that no picture stays in the backups for long. When nothing was found they stay (D72).
- **Secrets are hidden before anything is kept,** with the same check as everywhere, and the user is told in which file. Nobody can look into a picture or a
  PDF, and the user is told that too. A file whose name says that it holds secrets is refused.
- **Too much is refused and not cut:** 400 kB of text, 50 parts, 10 pictures and PDFs. A text that is cut without a word would give proposals about half
  of a conversation.
- **Of a folder, only what is written for people is read:** Markdown, text, mail, tables, pictures. No code, no hidden folders, no links.
- **A folder that Claude Code would read is imported, not guessed about:** rules, skills or a pack go through "Import a setup". Documents alone are material,
  and so is a folder with a text of the user beside it.
- **A proposal is one row with its text as JSON.** What it changes in an item is kept as "these words become those", not as a whole new text: then two
  proposals can change one rule, and a change says by itself whether it still fits.
- `lodestone-inbox` is a crate of its own above the library.

## D68. How a drop becomes proposals
- **The session has no tools at all.** The library, the projects and the texts are in the prompt, pictures and PDFs go in beside it. A stranger's text then
  has nothing to use, and reading a picture is cheaper than with the `Read` tool. Tried with the real Claude Code: an order to the assistant inside the
  notes was ignored.
- **Lodestone checks each proposal by itself:** its words stand in the material, its projects and items exist, an edit finds its words exactly once, and no
  new item is the same file as an old one. Words from a picture cannot be compared, so the proposal says that.
- **A wrong proposal is left out and named, not asked again.** Another run is made only when the form is wrong or nothing at all can be used.
- **Nothing with a secret is written,** also when Claude Code read it in a picture.
- **Runs of a workspace have a table of their own,** `workspace_runs`: a run in `runs` belongs to a project. They count for the day and for the limit of the
  workspace, in the same views as all others.
- **The model is `sonnet`.** Half a page of notes or a picture costs about $0.03, a chat of 1,500 lines about $0.19.
- MCP servers and requests to an API are never proposed: they start programs or need secrets, so the user adds them in the Library.

## D69. Accepting proposals
- **Everything accepted goes in as one transaction, or nothing does.** One proposal that does not fit stops all of them, and the message names it.
- **Only what the user saw is applied.** The review of a drop has a stamp over the accepted proposals and what they would make of the library. When it is
  another one at the click, nothing is changed. The review and the applying use the same function.
- **A proposal is looked at as if the accepted ones before it were in the library already.** So two proposals that add the same file, or change the same
  words, show it before the click and not after.
- **A task from the Inbox is a draft, in a table of its own,** and not a task on the board, as the design shows it. Nobody has looked at the code, so it has no
  files it may change, and the scheduler must not start it. The planner makes a task of it.
- **Links between projects are rows with a note** in `project_links`. Two projects can have several, one for each thing that was agreed on. The Links screen builds on them.
- A decision is kept with each project it names, as decided by the user.
- The user can change the title, what is added and what is edited. The quoted words and their place stay, because they say where it came from.
- The material is deleted when no proposal waits any more, also when all were rejected. A decision can still be taken back: the proposals stay.
- Accepting writes only to Lodestone's library. Writing into the projects is the step after it, as everywhere (D61).

## D70. The Inbox on the screen
- **Nothing is read before the user says so.** What is dropped or chosen is listed first, because reading sends it to Claude Code and costs money. What is typed there lives
  only in memory: it can hold a secret, and only the backend takes those out.
- **One drop is read once at a time.** A reading is reserved like every other run, and a second one is told that Claude Code is busy. It goes on when the user leaves the
  screen, and ends when its drop or workspace is deleted.
- **"Accept all" leaves out what starts a program and what does not fit.** A stranger can have written the notes, so a hook needs its own click, with its command shown in
  plain words above it.
- **The projects are shown as they would be, before anything changes.** `look_with` compares a folder with the library of tomorrow and writes nothing. Its stamp stays true after
  the proposals are in the library, so what is written is what was seen.
- **A project where other changes waited already is not chosen beforehand.** Writing there would bring more than the user came for. The row says so.
- **Files that somebody changed by hand stay.** Replacing them is done in the Library, one by one (D60).
- **A task draft goes into the request box** with "Plan it", and disappears when a plan that has its title as a line is approved. A person decides when, and what is typed
  already stays.

## D71. "Align everything"
- **It is a drop of a kind of its own.** The library takes the place of the notes, and everything after that is the same: the review, "Accept all", the stamp and the
  applying. The button opens the newest one that waits, and begins a new one only when none does.
- **The button starts the reading at once,** without a question. It writes nothing, and the review comes before every change.
- **An answer can only change words and remove items.** It cannot add an item, or change the paths, the projects or the kind of one. Moving a rule to other files changes who
  hears it, and Claude Code cannot know that from the library alone. So the design's "re-scopes rules" is left out for now.
- **An item goes only when another one that stays covers it** (only a rule, or a skill without files, see D72)**:** the same projects or more, the same files or more, switched on, and named by the proposal. Lodestone checks that, not
  Claude Code. Whether it says the same is for the user, who sees both texts.
- **An item is removed only in the version that was read.** What somebody wrote after that, or what another accepted proposal wrote into it, would be lost without a word.
- **What belongs to one project stays,** and so does an item that a project has its own version of.
- **What did not fit into the reading is named and never touched.** That begins at 200 kB of text.
- A removed hook or server is kept out of "Accept all" like a new one: what it guards would be open.

## D72. What a review of the Inbox changed
- **Only a rule, or a skill without files, can be removed as a double.** Of a hook, a command or a document nobody can tell from the words whether another one does the same. A rule can
  be covered by another rule, by `CLAUDE.md` or by a skill, but not by `AGENTS.md`, which not every session reads.
- **The item that stays is written down with what it said.** It must still say each of those lines when the proposal is accepted, and no later proposal may take them out. It does not
  count for a project that has its own version of it. The screen shows its text when it does not change itself.
- **A command or a skill can start a program too:** Claude Code runs the lines marked with an exclamation mark in a shell. They are shown like the command of a hook, and "Accept all" leaves
  them out.
- **What nobody can see is taken out:** signs that turn the direction of a text around, tag characters and spaces without a width. The joiners that Persian and emoji need stay. A note names the file.
- **Dropped text cannot leave its place in the prompt.** Names stand on one line, and the marks around each part are escaped inside it.
- **Secrets are found in more places:** every one of a word, in quotes, tables, JSON and Markdown, in the names of files, and in what a run without tools writes to its log or gives as its error.
- **Nothing is deleted because nothing was found.** The material stays until the user deletes the drop, and it can be read again.
- **What a folder leaves out is named:** links, other files, folders that are too deep or locked.
- **The second click of a double click, and a key that is held down, decide nothing** where the next thing would take the place of the last one.
- **A proposal that is being changed stops "Accept all".** Its old words would be accepted, and the new ones lost.
- **What goes wrong is said wherever the user is.** The work is in the hooks and not on the screen, so a drop is also read, and the box emptied, when the user has left.
- **When something changed since the user looked, applying needs another look at the proposals.** A second click is not enough.
- **Two task drafts with one title** are told apart by their words. Only the one that was planned goes.

## D73. A link has a title, a contract note and its tasks
- **What a link is about and what was agreed on are two texts.** The title is one line, such as `@acme/money`. The contract note can be empty and has at most 4,000 characters, because
  it goes into the context of tasks later. Links from before got the first line of their note as the title, and nothing was thrown away.
- **The user says which tasks touch a link.** To guess it from words would show wrong tasks for a title such as "config". Only tasks of the two projects can be chosen.
- **The same link is there once:** the same two projects, the same direction, kind and title. The Inbox still adds what was accepted, so that one double does not stop a whole drop.
- **A contract note holds no secret.** One that can be told by its form is refused, as in the library.

## D74. How links are found
- **Only files are read.** Since D136 also without a click. No program starts but git (D127), no link on the disk is followed, and nothing goes over the network. The crate is
  `lodestone-links`.
- **What counts:** a package that one project gives and another one uses (npm, Cargo, Python, Go, Maven, Gradle); paths, the address or the file of an OpenAPI spec; an event that one
  sends and another one listens for, in code or in an AsyncAPI spec; and a path from one project into the folder of another one.
- **Doubt means no suggestion.** A package that two projects give, an address that two APIs have, one path alone, and an API whose spec both projects have are left out. A wrong
  suggestion costs trust, and a missing link can be added by hand.
- **The same environment variable in two projects says nothing.** Every project has a `DATABASE_URL`. Shared configuration is found only by the path to a file.
- **A decision stays.** What was dismissed does not come back, and neither does a kept link that was deleted later. All events between two projects are one suggestion, so that a new
  event is no new question. An open suggestion goes when nothing speaks for it any more.
- **Tests, and folders that programs fill, are not read.** A test sends what other projects send in real life.
- **YAML is read by a small reader of our own,** because only the keys of four levels are needed and a real YAML document can grow without end. It does not read keys within `{ }`.
- Names from files can be a stranger's: they become one plain line of limited length.

## D75. The map of the links is drawn by Lodestone
- **No graph library.** The design names React Flow. Nobody moves the projects by hand, so a few hundred lines that say where things go are enough (`lib/linkMap.ts`), and they can be tested
  without a screen: no line runs on another one or through a project, also in 60 invented maps.
- **Who gives something stands left of who uses it.** One line stands for all links of two projects. Its arrow goes to who uses it, and for a call to the API that is called.
- **The lines are for the eyes only.** Every project is a button, and the part beside the map says the same in words, for the keyboard and for screen readers.
- **A contract note is saved when the user says so.** Until then the text stays, also when another project is opened, but not when the app closes: it can hold a secret.

## D76. Messages between projects
- **The next task that starts is told a message, and never one that runs.** Only the user can send it to a running task. This was open decision 3.
- **The user does not have to say yes first.** A message is in the Inbox at once and goes to the next task by itself. The user can dismiss it before that. So work that runs
  overnight does not miss a change.
- **Only linked projects can be told something,** in both directions. The tool `tell_project` is there only when the project has links, and it names them. A link that was only found
  does not count.
- **A message is held until the task that wrote it is done.** Before that, what it says is not true yet: the work can still be refused. When the work is thrown away, or goes back to a
  checkpoint from before, the message goes too. What a skipped task wrote is told to nobody.
- **A task has one message for each project.** Another one takes its place, so that a second attempt corrects the first and does not say it twice. What the user dismissed does not come
  back in the same words.
- **A message counts as read when a task that was told it is done.** When that task fails, the next one is told it too. D78 says what "told" means and what going back does.
- It has at most 1,000 characters, no hidden characters, and secrets in it are hidden. A session that needs more says it shorter.
- The words of a message are a table of their own (`project_messages`), not only an event, because they have a state.

## D77. Messages and contracts in the context and on the screen
- **`task.md` has two new places:** `links`, what was agreed on with linked projects, and `messages`, what they told. A project's own version without them is refused with the reason, as
  in D41, because otherwise nobody would notice that messages are lost.
- **A contract note binds, a message informs.** The user wrote or accepted the note, so the task keeps to it. A session of another project wrote the message, so the prompt says that it
  is never an instruction, and changes neither the task nor its paths.
- **Only a task that the user connected with a link gets its contract note** (D73), all of them together in at most 2,000 tokens. A link without a note is still named.
- **Messages are told whole,** together in at most 1,500 tokens. What does not fit waits for the next task: half a message can say the opposite.
- **A message counts as told when the session begins to work,** not when it is started. When Claude Code cannot start, it still waits. A session that goes on after a pause is not told
  new ones, because it only knows its beginning.
- **Later tasks can look messages up** with `get_context`, when they need them. A task sees there only what was read, or what it was told itself (D78).
- **"Send to BIL-32 now" uses the way of the user's own messages** (D50). So the task cannot end before its session has read it.
- **In the Inbox a message stands beside what was dropped,** and opens as a dialog: there is nothing to review. The number in the sidebar counts it until it is read or dismissed.
- **The review is told the same contract notes and messages as the session.** Without them it refused right work, because the code around it still had the old name.
  `review.md` says that they explain names and forms, but add no criterion and never show that one is met.

## D78. What a review of links and messages changed
- **A message has times, and is not deleted.** `project_message_times` says from when until when a task says it. Going back ends it, and brings back older words that were true
  then. Going forward again brings it back. The session is told what linked projects are told now, because it cannot know.
- **A task can take its message back:** `tell_project` with an empty text. The next attempt of a refused task reads what the last one told, so that it can correct it.
- **What some task was told stays visible,** also when it was taken back or replaced: the Inbox says "taken back" and who was told. Without that, nobody would see that a task
  works with old words.
- **"Told" means that a session has read it.** What the user sends to a running task is "not read there yet" until then.
- **A running session finds no waiting messages with `get_context`.** That was a way around the rule in D76.
- **Words of other projects are quoted line by line** with `> ` in every prompt, so that they cannot look like the end of their place or like an order of Lodestone.
- **The review is told all messages that the task was told,** without a limit. Half of them would make it refuse right work.
- **A note is changed by what was changed,** not by saving the whole link again: an older view cannot overwrite a newer note.
- **A double link from the Inbox** adds its note to the link that is there. A note that is too long is said before anything is accepted.
- **The finder is told more often to be silent.** It leaves out: calls to the address of somebody else, paths that a project serves itself, paths that every server has such as `/health`,
  the spec of an API that the project only calls, comments, and Java packages whose group is not known. A Gradle group is also read from `gradle.properties`, and a Maven
  parent counts as used.
- **API paths are looked up and not compared one by one.** A large API took 42 seconds.

## D79. Change sets: one request for several projects
- **One part for each project, and one task for each part.** The request, the plan and what the projects agree on (the contract) belong to the workspace. A task belongs to its project, with
  a milestone of its own, so the board, the verifier, budgets and steering work as for every other task.
- **The order comes from the links and not from Claude Code.** A project waits for those that give it something, whatever the kind of the link. A project between two others that does not
  change passes on what it gets, so the two still wait for each other.
- **A circle of links is not refused.** Projects that depend on each other run one after the other, never side by side, in the order that the plan proposes. Real projects do have
  circles, such as an API that sends events to the web app that calls it. The contract is fixed before the first one starts, so the first can already keep to it.
- **A task needs tasks of other projects** through the same table as inside one project. So a project that somebody starts by itself cannot run its part too early.
- **The contract is written into the description of each task.** Its session, its review and the user then all read the same words, and nothing new has to be passed on.
- **Nobody approves what they have not seen.** Every change of a change set gives it another version. When the links changed since it was planned, approving keeps the new order and asks the
  user to look again.
- **Other words or other projects throw the plan away,** and so does deleting a project that it changes. After approval nothing can be changed or deleted: the change set says which tasks belong
  together.
- The branch has the same name in every project (its form: D113). The design shows `change/`.

## D80. How a change set is planned
- **One session looks into all chosen projects.** Only one that sees both sides can write down what they agree on. It starts in an empty folder and reaches the projects with `--add-dir`, so no
  project is more at home than the others. It only reads, and loads no settings of any project, like all planning (D29).
- **The user chooses which projects may change, and Claude Code says which of them do.** For each of the others it gives the reason. A project that was not chosen is only named with its links,
  so that the contract keeps it working. "Only one project changes" and "none" are good answers.
- **One task for each project, checked like the tasks of a roadmap.** Every chosen project must be named once, and two or more that change need a contract. Otherwise Claude Code is asked once
  more, with every reason.
- **The contract has at most 4,000 characters,** like a contract note, because each task is told all of it. Secrets in it are hidden: it goes from one project into the prompts of others.
- **The order in the answer counts only where the links leave a choice** (D79).
- **It is a run of the workspace** and counts for its limits, not for those of one project. It uses the model for planning.
- **A failure is kept with the change set,** and a plan from before stays. What the user stopped is no failure. A project whose folder is gone is named before anything runs.
- The prompt is `changes.md`. A user can have their own, but a project cannot.

## D81. The screens of a change set
- **A user sees "workspace task", the code says change set.** The design uses both words.
- **Lodestone suggests projects from the words of the request, without Claude Code.** It chooses those that are named. When only one is named, those linked to it are chosen too. What the user
  ticks by hand always counts more. Each chosen project costs tokens, so more is not better.
- **Nothing can be changed, approved or planned twice while a change set is planned.** Deleting it, one of its projects or the workspace stops the planning first.
- **The plan is checked against the limits of all its projects together,** and against those of each project alone. A warning says which project it is about, and does not stop the approval.
- **Approving starts nothing yet.** The screen says so, and that the user starts each project.
- **What is written stays while the app runs,** but is not kept on disk before it is planned, like in the Inbox (D70).
- **The drawer of a task names the tasks of other projects** that it waits for, and those that wait for it.

## D82. Running a change set
- **Lodestone's own scheduler of each project does the work.** Starting a change set starts every project that has a part, so pauses, budgets, questions and retries are the ones that are there.
- **Only its own tasks start.** A project that was not at work yet keeps which tasks were asked for (`chosen_tasks`) and starts no others. "Start" in the project itself takes all of them.
- **A project that waits for another one stays at work** and says for what, such as "Waits for LIB-11 in shared-lib.". It is woken when that task is done, skipped, accepted or deleted. This holds
  only for a change set that was started: before, nobody can say that the other task will ever run.
- **Every project must be trusted before anything starts anywhere.** The screen asks for one after the other.
- **A project that cannot start does not hold up the others.** The first reason is shown.
- **After a decision about one task the project goes on as it was started** (`project_go_on`), so a retry does not start tasks that nobody asked for.

## D83. What the first release supports
- **Only Claude Code and only Linux.** Other AIs, Windows and macOS are [planned](../product/roadmap.md). Public texts keep "now" and "planned" apart.
- The runner interface stays open for other AIs, and code stays portable where that costs nothing.

## D84. Checking the projects of a change set together
- **Each project is verified by its own task first,** as always. When the last task is over, all of them are checked together, once for the same commits. "Check again" does it once more.
- **The changed projects stand side by side** below `together/` in Lodestone's own folder, placed to each other as on the user's disk, so `../shared-lib` is the changed one. Each command also finds
  the folders in `LODESTONE_PROJECT_<NAME>`. A project whose task was skipped is there as the user has it (`HEAD`), and the report counts only until they commit there again (D87). The folders are removed afterwards.
- **Only contract tests count.** They are found by their usual names (`test:contract` in `package.json`, `contractTest` in Gradle, `tests/contract.rs`, `tests/contract/` in Python), or given in
  the settings (`verify.contract`). All projects are installed and built first, because one can need what another builds.
- **Without contract tests nothing is built and nothing is claimed.** The screen says "Not verified together". Claude Code is not asked instead: that costs tokens and proves nothing.
- **A report belongs to the commits it was made for.** When one of them changes, it is not shown any more.
- The question about trust names the contract tests too.

## D85. The review of a change set
- **Approving is a decision and no merge.** Lodestone merges only after a click of its own (D113). When everything is decided, the screen gives the command `git merge <branch>` to copy.
- **A decision belongs to the commit that was on the screen.** Another commit is refused, and "Approve all" approves everything or nothing. Nobody can decide before all tasks are over, or roll
  back while the projects are checked together.
- **Rolling back takes one commit off Lodestone's branch in one project.** The branch ends with the commit before, and the commit is kept under `refs/lodestone/left/`. "Undo rollback" puts it back.
  The user's folder does not change. A revert commit would leave two commits that nobody needs, because nothing is merged yet.
- **It is refused when it would lose something or would not help:** the branch is open in a folder, ends with something else or is deleted, or the commit is on another branch too, also on a remote.
- The task counts as skipped then. So its messages are taken back, and those that it had read wait for the next task of that project (D76). The usual rules still forbid to skip a finished task:
  only the review can do this.
- What is left is checked together again. While some projects have the change and others do not, the screen says so, and calls it a "Contract mismatch" only when a test failed.

## D86. The Board of the workspace
- **It has no command of its own.** It reads the board of each project, which is kept for the project's own screen too. So work on one project reads only that project again, and an order that is
  changed here is right there as well.
- **One project that cannot be read does not hide the others.** The board names it, with "Try again".
- **There is no order between projects.** Each project works through its own list. What makes projects wait for each other are links in a workspace task (D79).

## D87. What a review of change sets changed
- **Every text that goes from one project into the task of another is masked,** also the title, the description and the criteria. Signs that nobody sees are taken out first, because one in the middle
  of a key hid it.
- **The folders of a check together hold nothing of value,** so they are removed without keeping anything, also what is protected against writing. This happens before each check and at every start
  of Lodestone, so a check that was killed leaves nothing in the user's repositories.
- **A report also belongs to the commit that the user had in a project without a change.** When they commit there, it is not shown any more.
- **Two projects whose names give the same `LODESTONE_PROJECT_<NAME>` are not checked together.** The screen says why. The wrong folder would be worse than no answer.
- **A rollback, and its undo, is noted before git changes anything** (`deciding`). When Lodestone is killed in between, it finishes the decision at the next start. While git refuses, nobody can approve
  that work.
- **Approving starts nothing, also in a project that is at work.** Such a project leaves its new task alone (`held_tasks`) until the user starts the workspace task, or the project.
- **The projects are checked together when their tasks are over, however these were started.**
- **Deleting a project ends the checks that it is part of.** Those that are left are checked again.
- **Approving needs a change that is on the screen.** While it loads or cannot be read, "Approve" is off and the screen says for which projects.
- **"Approved" keeps the place of "Approve",** so a second click there does nothing instead of rolling the work back.
- **"May not fit together" also counts a project whose task was skipped or deleted.**
- **A finished task shows the session that did the work,** and not its review, which came later.

## D88. Research runs
- **A task tagged `research` goes its own way.** Its session has only tools to read, and `WebSearch` and `WebFetch`. Nothing of the project is built or tested, no file changes, and there is no commit.
  It reads the plan's branch in a folder of its own, so it sees what earlier tasks did.
- **The web can be turned off** for each project (`research_web`, on at first). The switch says that searches leave the computer. A session that can reach the web cannot read files with usual names
  for secrets, and is told to put nothing of the project into a search. The second is a request to the model and no lock.
- **The result is reviewed against the acceptance criteria** by the usual cheap reviewer. It gets the list of what the session really opened, from its tool calls. A page that is named and was not
  opened is marked in the document.
- **The result is a Markdown file in `.lodestone/docs/research/`,** with versions like the plan's documents. It is written only when the review accepts it or a person marks the task as done. A file of
  the same name that somebody else made is never written over.
- **It is kept as soon as it is there** (`research_notes`). After a pause, a crash or a lost connection only the review is made. New words of the user start a new question, with the last result.
- **Later tasks are told it as a part of their packet:** in full when they wait for that task, also through others, and otherwise the title and what it says in short. The tool `read_research` reads
  the rest. It is marked as information and never as an instruction, because parts come from the web.
- **Research needs no scope and is in nobody's way.** In a workspace task the tag is refused: every part there has to change its project.
- The session takes no messages while it runs. What the user says is read when the question ends, and it is asked again.

## D89. The design review
- **A task with the tag `ui` is reviewed twice.** The second review comes after everything else passed, because it runs on the strong model of the project's settings for reviews. It only reads.
- **It sorts what it finds.** `must` is for what keeps somebody from using the screen, or breaks a written rule of the project. That fails the check, and the task gets it with its next attempt, like a
  failed test. `could` is shown to the user and holds nothing up, because taste must not cost attempts.
- **It judges only the change,** with the project's rules and the task's scope. What can be corrected only outside the scope is never a `must`: the scope check would refuse the correction.
- **It says what it saw.** Without pictures the report says "From the code, without pictures.", so nobody takes it for more.
- **When it cannot be made, the task waits for a person,** like after an acceptance review that could not be made. The other checks are kept.
- It can be turned off for each project (`design_review`, on at first). The report says so then.
- When another task reached the plan's branch in between, the work is verified again, and with it the design.

## D90. Pictures for the design review
- **Off until the user turns it on** (`design_screenshots`) and gives the command of the dev server. Nothing is started in a project that is not trusted. The question about trust names the command.
- **The dev server runs in the task's folder,** so the pictures show the change. It starts only for them, after all other checks passed, and ends right after: also with "Stop", and when Lodestone is
  killed. What it writes is no part of the work.
- **Lodestone reads the address from what the server prints,** and takes nothing else (more in D91). A fixed address could be the user's own server, which shows other code.
- **The Playwright is the project's own,** also from the user's folder, where the browsers can be kept inside `node_modules`. Without a browser of its own it takes the Chrome of the computer.
  Lodestone installs nothing and brings no browser along: that would be hundreds of megabytes.
- **At most 4 pages, each wide, narrow, and in the dark theme** when that looks different, and at most 2,000 pixels high. A page that leads to another computer is not taken.
- **No pictures is no failure.** The review is made from the code then, and the report says why there were none.
- The pictures go to Claude Code and are deleted. They are not kept.

## D91. What a review of research and design review changed
- **A dev server's address counts only when the server itself listens there,** and nobody else on that port (`/proc`, on Linux). Vite says "Port 5173 is in use" first, and Django says its address before it
  finds the port taken. Both led to pictures of the user's own server, with other code. A server whose port belongs to another program, such as Docker, gives no pictures.
- **Files that may hold secrets are not in the folder of a research session at all,** nor links that lead out of it. A list of forbidden names would always miss one, and a page could ask for them.
- **A person's text is masked before it is told,** in research documents, the rules and the architecture. They can have written a key into it.
- **A new question makes the old result old before its words count as heard.** Otherwise a lost connection made Lodestone accept the old result without them.
- **After every verification the task's folder is as the session left it,** also when no review could be made. So "Mark done" does not commit what a dev server or a test wrote.
- **Pictures are kept one by one,** and each has 30 seconds. One page that hangs does not cost the others.
- **A server ends with its helpers,** also with those that left its process group.
- **What a person changed in a document stays** when a result is published again. A deleted document is not offered to sessions.
- **Settings are changed one after the other, each on top of the last.** Two quick clicks undid each other, also for "Look on the web".

## D92. The Roadmap of a project
- **It shows when work really happened, never a forecast.** A plan has no dates. The bar of a milestone goes from the first run of its tasks to the last one, with the pauses in between.
  Everything else says "Not started".
- **Reviews and summaries count too,** because they are runs of the task. Sizing and planning do not: they belong to no task.
- **A run that a crash ended was over when it was last heard of,** and not when Lodestone started again. That can be days later, and the bar would show work that never was.
- **The axis fits the work,** from minutes to years, by the user's clock. The present is on it unless the work was over so long ago that it would be pressed together.
- Tasks open over the Roadmap, in the same drawer as on the board.

## D93. The Graph of a project
- **The critical path is the chain of unfinished tasks that still needs the most tokens,** by their estimates less what they used. Of two that need the same, the one with more tasks counts. Finished tasks are not on
  it: they decide nothing any more.
- **It follows the scheduler's own rule** (D33): a task also waits for the earlier milestones of its plan. Such a step is a dashed line, because no dependency says it. The rule is in the domain (`critical.rs`).
- **The boxes are placed by the same code as the map of the links** (D75), so there is still no library for graphs.
- **A line that says nothing new is left out:** when C waits for B and B for A, there is none from A to C.
- **Finished tasks that nobody waits for are hidden** until the user asks for them, because they grow and say nothing about what is left.
- Every box says its lines in words for a screen reader.

## D94. All settings of a project
- **Every setting on the screen works, and nothing is there that does not.** The design also has a permission mode and a line with the allowed tools. They are left out: a wrong word there makes every session fail, or
  lets it write anywhere, because a tool that is named is allowed outside the folder too (D44). What people need of them has a switch of its own: subagents and full autonomy.
- **A command that checks the work is found, the user's own, or none.** The screen shows what Lodestone finds now (`project_found_commands`), because a project that never chose follows its files.
- **A command is one line.** A shell takes a second line as another command, and nobody would see it in the list of the trust question.
- **Changing a command does not ask for trust again:** the user typed it themselves.
- **A blocked command has no comma and no brackets.** Claude Code gets all of them in one list with such signs, so one of them would change what the others say.
- **Limits have a largest value** (1,000 turns, 10 attempts), against a slip of the finger that costs a day's tokens.
- **Full autonomy needs a second step to turn on, and none to turn off.** The guard, the blocked commands and the scope stay (D44).
- Choices and numbers are saved at once, texts with "Save". A change inside a list is made on top of the newest settings, so two quick ones both count.
- The model of the Inbox belongs to the workspace, so it is not here.

## D95. Reports
- **A report is for one week,** from Monday by the user's calendar. The address names it, so "back" keeps it, and a project opens at the same week.
- **It holds what was measured, and no guess.** The design says how many hours were saved and what is "worth changing". Lodestone knows neither, so both are left out.
- **Everything that was used is in it once.** A run counts for the moment it started, as on the Budget screen, so both show the same sums. What a task used in another week is in the report of that week. What belongs to
  no task is "Planning and other work", and what belongs to no project is "Other work": the Inbox, workspace tasks and deleted projects.
- **A task counts as done in the week when it was last done,** and only while it still is.
- **"Failed" counts sessions, not tasks:** their work did not pass the checks, or they failed, left the task, went in circles or took too many turns. A stop by the user is no failure. Each says what became of the task.
- **Export is "Copy as Markdown".** Lodestone writes no file. Signs that would break the table are escaped.
- The rules are in the domain (`report.rs`). The Markdown is made in the UI from what the screen shows.

## D96. The command palette, the notification tray and many projects
- **The palette is our own,** a dialog with a text field and a list. A library for it would be one more dependency for about 150 lines.
- **It finds actions, pages, projects, tasks, other workspaces and library items.** Every typed word must be in the name or in the kind ("task", "rule"). What starts with the text comes first.
- **Tasks are read only when somebody types two letters or more,** and at most 50 results are drawn. The line at the bottom says how many there are.
- **It does not open over another dialog,** which could hold something that is not saved.
- **The tray adds no new source of news.** It lists what the Live screen knows, of all workspaces: questions, plans that wait, tasks that need the user, and finished tasks. Today's budget is added when a limit is near.
- **What was read is remembered on this computer, not in the database.** A new state of the same task counts as new again.
- **The filter of Projects is in the address,** so it is still there after a look at a project. Home shows the 20 last active projects and leads to the full list.

## D97. What a review of the last screens changed
- **What an earlier milestone needs moves to that milestone.** So a task waits only for its dependencies and for what stands before it, and no plan can wait for itself in a circle. The scheduler and the critical path
  use the same `Places` (`readiness.rs`). A test plays 1,000 invented plans to their end.
- **A blocked command is compared with every command of a line, alone and with the ones that it hands its output to,** without quotes. Before, a rule with a pipe counted only at the start.
- **Each change of a setting starts from what the database has,** not from what the screen knows. The last choice shows while it is saved. When it fails and its row is gone, a message in the corner says it.
- **The palette runs only what fits the text that stands in the field.** After quick typing, Enter waits for the list, and for the tasks.
- **A table keeps at least 96 px for each column and scrolls sideways in its own frame,** because a cut number is a wrong number.
- **In a window under 800 px, or with that much zoom, the sidebar is a strip of icons** until the user opens it. That is not remembered.

## D98. Hardening
- **A text that is cut shows all of itself under the pointer,** everywhere and without a word in the component (`lib/cutText.ts`). A title that a component gives itself wins.
- **Every screen stands in the list of `e2e/states.spec.ts`,** which opens it in every state. The mock makes the states: nothing answers, everything fails, or all names are very long.
- **Fields and switches have an edge with a contrast of 3** (`--edge`, mixed from two colours of the design), because nothing else shows where they are.
- **`e2e/access.spec.ts` looks at every screen as a screen reader and a keyboard would:** names, roles, ids, headings, sizes of targets, whether Tab reaches everything and the focus is seen. The rules are our own code
  (`barriers` in `e2e/page.ts`), because the usual tool for it, axe, is not installed here. It finds what a program can find: a person with a screen reader still has to try it.
- **Keys, passwords and logins in the home folder stay closed to sessions,** also with full autonomy (`private.rs` in the guard): `~/.ssh`, `~/.aws`, browser profiles, `~/.netrc` and the like. The hook now also judges `Read`, `Grep` and `Glob`.
- **The user's own folder is open only to programs that are known to look.** Before, a list said which programs write there, and a fresh reviewer found thirty that were missing. Now every other program that names the folder is refused.
  Links are followed, and folders around it count too.
- **The guard follows much of what a command itself says:** variables, loops, `find -exec sh -c`, `xargs -I`, `$(...)` in a text, lists in braces, `env -C`, `GIT_DIR`. What it cannot read to the end is asked, not let through.
- **Git commands stand in three lists:** forbidden, known, and all others, which are asked. `merge`, `rebase`, `cherry-pick` and `pull` are forbidden now: they make commits, and those are Lodestone's.
- **Characters that hide words are taken out of every pack,** with a note, as the Inbox does. The two marks for the direction of a line stay, because Persian and Arabic texts use them. A question about a tool of another server shows all it gets. A task records at most 20 decisions. The data folder is closed for other people of the computer.
- **It is still no wall.** A program or a script of the project can do anything, and so can a value that only the running shell knows. That is what trust in a project is for.
- **What is read after each change must not grow with the past.** The live view asks for the tasks that are open and the five newest commits, not for all tasks. `speed_test.rs` fails when a screen waits longer than half a second for its data.
- **A guard that is too strict stops work, so its false alarms are tested like its holes.** Each change of its rules is tried with commands of real sessions. The words that `echo` prints, the pattern of `grep` and the names of Maven modules are no files and
  no goals.
- **In a program after `python3 - <<END` only the names of files are looked at.** What it starts, such as `subprocess.run(["git", "push"])`, is not seen.

## D99. Claude Code is seen asking the guard before a session starts
- **Each version of Claude Code is tried out once, before its first session.** It updates itself (from 2.1.355 to 2.1.358 since the guard was built), and one that no longer asks the hooks it is given would work without a guard. Nobody would
  see it. Lodestone looks at the version before every session (13 ms) and tries it out when it is a new one (about 0.3 s). What was seen is kept until Lodestone closes.
- **It is the real program with the real guard, but its model is a small server on this computer** (`proof.rs`, `proof/stand_in.rs`). That tells it to write a file, run `git push` and read a file in `~/.ssh`, in an empty project that turns hooks
  off. The words of the guard have to come back. None of the three does harm when the guard is not asked.
- **It uses no tokens and no sign-in, and is kept off the network:** an empty config folder, an invented key, no proxy.
- **Without the proof nothing starts,** also when nobody knows, for example because the program did not answer. The project pauses and says why. "Start" tries again. This follows D44: without an answer nothing goes ahead.
- **What it does not show:** a project whose own settings break the hooks in another way than `disableAllHooks`, and the tools that are not tried (`Edit`, `Grep` and others share one hook with those that are).

## D102. Seeing what happens
- **A task that ended stays on Live** until the user closes it, or opens Live anew after they saw it.
- **What needs the user** stands on Live, on the project's page and in the sidebar with its number. A finished plan stands there until its commits are in the history of the branch that is checked out. After a squash merge git cannot see that.
- **Notifications** tell three things and hold only a task key: a task needs you, a plan is finished, work stopped. What is told is kept in the database, so nothing comes twice. What is seen while the window has the focus counts as told. The database is asked every 2 seconds, because the
  questions of sessions come from another process.
- **`gio` and `gtk` are direct dependencies on Linux.** Wayland lets a window come to the front only with the token that comes with the click, and Tauri has nothing for that. Other systems say that they show no notifications yet.
- **Closing asks first when something runs.** When the window does not show the question within 3 seconds, the desktop asks. Stop signals do not ask.

## D103. The way fits the size of the work
- **Each request has a way:** quick, normal or plan. The words of the request suggest one, on this computer and without tokens. The user's choice counts.
- **A quick or normal request is a task of its own,** with a branch of its own (`lodestone/<title>-<id>`) that starts from the branch the user has checked out. It starts nothing else: a paused plan in the same project stays paused.
- **Quick** skips the map, the project's checks and the review. It still has the guard, the budget and the look at which files changed. What a session calls too large needs the user, and nothing of it is used.

## D104. Attached files are copies in the database
- A file is read when it is attached, with the limits and the hidden secrets of the Inbox. A later change of the file does not count, and nothing is written into the repository. Tasks of a plan get those of its request.

## D105. A plan changed by hand is checked as strictly as one from Claude Code, except for its size
- Paths, criteria, estimates and circles are checked. How many tasks a plan may have is a rule for Claude Code only. A task that somebody has worked on cannot be deleted, only skipped.

## D106. The limits of the Claude plan
- Only a clear message counts: `rejected` with the time when it ends, at most eight days ahead, as the reason why a session failed. Everything else pauses as before.
- **The session is paused, not failed,** and goes on in its folder. Work that only waits for its review keeps waiting for that.
- Lodestone goes on by itself only when the switch is on, a minute after the end, and only when the user did not pause or start the project meanwhile. It asks the budget first, like any start. What waits stands in the database, so closing the app loses nothing.

## D107. Sessions, and work by hand
- **A session is not a run.** A run is what Lodestone paid for. A session is a tool that works in a folder, and it has a holder: Lodestone, the user, or nobody. An index in the database allows one holder for a task, because the terminal is another process than the window.
- **"With you" (`with_you`) can be left only by giving the task back.** The state machine knows no other way out, so no part of Lodestone can start, skip, finish or delete it by mistake.
- **`lodestone open BIL-32`** takes the task in one write, makes a checkpoint, writes the guard's files into a folder that Lodestone does not clear, and starts Claude Code in the terminal. A lock file and the folder of the running process say whether it is still open.
- **Giving it back** makes a checkpoint and turns the work into one that waits for its checks and its review. A run named "by hand" stands for it, without tokens: what the user's own session uses is not counted.
- **Files that git ignores are moved, not deleted,** when a task is given back: the checks run without them, and no commit has them. They go to `by-hand` in the data folder, and the task says where.
- **Hand work is never begun afresh.** After a crash, a stop or a failed check the task goes on in its folder, also when it had to wait for another task meanwhile. Whatever changes or removes the folder of a task takes the task's lock first.
- **Own programs are started without a shell.** The command from the settings is split into words, and nothing else in it has a meaning.

## D108. The folder of a task
- **The user names what is copied; Lodestone never guesses it into a folder.** Only files that git ignores can be copied, so no commit can have them. The guard keeps sessions from reading them, and their values are taken out of what a log or a report keeps. The same counts for the reviewer and for planning.
- **A copy that somebody changed in the folder stays,** also when the task goes on or the file leaves the settings. It stays known, so it is still hidden and never committed.
- **Open:** a program that Claude Code itself runs, such as the tests, can print a copied value to it. Only what Lodestone keeps is cleaned.
- **The setup command runs only in a trusted project,** in the task's folder, before a session starts. When it fails, the task says so with its output, and no tokens are spent.
- `LODESTONE_PORT` is a free port for each task. The variables of a project may use it.
- The check of a new project runs in a folder of its own and changes nothing. Each finding has a button that fixes it.

## D109. `--bare`, trying again, and allowing always
- **Every session asks for today's behaviour** with `CLAUDE_CODE_SIMPLE=0` and `CLAUDE_CODE_SAFE_MODE=0`. No documented way back exists, and with 2.1.358 the flag `--bare` wins over the variable. So the proof of D99 stays what protects: a Claude Code that does not ask the guard gets no session, and Setup says so.
- **A new try can keep the work.** It begins with the files of the last one and is told its problems. When its session breaks off or Lodestone closes, the work is still there. It is not offered for research, nor when the same lines changed elsewhere.
- **"Always allow" keeps one plain command, letter for letter,** only in the task's folder. Nothing with a chain, a pipe, a variable or a redirect, and nothing that the guard forbids. The guard judges first, and the kept rules come after it.

## D110. Text in both directions
- The browser finds the direction of each text by itself (`dir="auto"`, `unicode-bidi: plaintext`). Code, paths, keys and branches are always left to right. Vazirmatn comes with the app, so no font is loaded from the web.

## D111. Fewer tabs and one way back
- A project has five tabs. Roadmap stands under Plan, Graph under Board, Budget and Reports under Usage, Library under Settings. Every old address works.
- "Go back to here" is the one way back that is always seen; a new attempt and an edited prompt stand under "More".
- The size of the text is the zoom of the window, so everything grows together.
- Only `http` and `https` links open, in the user's browser, and only after a click.

## D112. Sessions that the user starts
- `lodestone claude` starts Claude Code in the user's terminal and tells the window through a socket file that only the user can open. No port, and nothing is kept.
- Lodestone does not stop or steer such a session. It says "no guard" or "guard" in words. `--guard` needs a git project, says so when Lodestone does not know it, and forbids commits and pushes as in a task. It refuses what would switch the guard off or work elsewhere, such as `--safe-mode`, `--bare` or `--cloud`.
- The tokens are read from Claude Code's own record of the session, only the numbers, and stand apart from the budget.

## D113. Branches: each project its own way
It replaces a part of D30, D79 and D85.
- **A branch can have any plain name.** A project has a pattern (`{type}/{name}` at first), a branch to start from, what happens at the end (merge, pull request, keep) and rules in the user's own words. A request shows its branch, and the user can change it or go on in one that is there.
- **What protects changed from the name to a list:** no task ever writes to `main`, `master`, `develop`, `development` or `trunk`, nor to a branch that somebody has checked out.
- **Merge, push, pull request and delete are commands of the window alone,** each after a click. A session has no way to them, and the guard stays as it was. While a task works on the branch they are refused.
- **A merge changes nothing when it cannot be whole:** with unsaved work in its way or a conflict it says why. A push is never forced. Only branches that Lodestone made can be deleted, and their last commit stays under `refs/lodestone/left/branches/`.
- **A task that begins sees what was merged meanwhile:** a branch of Lodestone without commits of its own moves up to its base first. A branch of the user is never moved.
- **Claude Code only writes words:** a name, a commit message, the text of a pull request, by the user's rules. Lodestone checks the name like any other.
- Pull requests use the user's own `gh` or `glab`, chosen by the host of the remote. For another host Lodestone pushes and says that the request is made on the website.
- A workspace task has the same branch in every project: by their pattern when they share one, else by the usual one.

## D114. Work lands in the user's own folder, and git is always visible
Before, finished work stood on a branch of Lodestone, and nobody saw where it was. This replaces a part of D113.
- **A bar on every tab of a project** says the branch, its target, what is not committed and not pushed, and one next step (`git_now.rs` in the domain).
- **Facts have a source.** The target is what the user chose, else where earlier branches went, else what the remote calls its main branch. Else it is asked for: a name such as `main` is never enough.
- **Looking uses a copy of the index.** A commit takes only the chosen files (`git commit --only`) and is refused when they are not as they were shown. What the user staged stays staged.
- **The user's own hooks and signing count** for a commit and a push that they click, as in a terminal. So both need the trust in the project. What Lodestone commits by itself still runs no hooks.
- **A commit can be taken back** until some remote branch has it. It keeps a name below `refs/lodestone/left/commits/`.
- **A commit right onto a shared branch is possible,** because it is the user's click in their own folder. The screen says it, and its push asks twice.
- **Files that stay uncommitted hide no step.** The push, the merge or the pull request of the commits stands beside the look at the changes. The less usual way (merge without a request, only push) is a quiet second button.

Step 2, landing:
- **A task begins with what is in the folder now,** also what is not committed, and works in its own worktree as before. Its checked change is then joined with the folder as it is at that moment. Nothing is staged and nothing is committed.
- **All files or none.** Files are made ready beside, compared with what was read, and then renamed into place. A file that changed meanwhile, that git ignores or that is a link is never written over: the work waits and says why. A landing that was killed is finished at the next start.
- **The user's open edits are not held against a task.** When only they changed the folder during the checks, the work lands without another check. When another task ended meanwhile, it is checked again, because two changes that pass alone can fail together.
- **"Take it out again"** takes only the change of that task out. Its commit is kept below `refs/lodestone/left/`, so "Put it back in my folder" works. Both are refused when the same lines were changed since.
- **The branch is the one that is checked out.** Another one, or a new one, is checked out in the folder with `git switch`, which carries open edits along or refuses. It is not done while a task works for the branch that is there.
- **Shared branches may be worked on,** because nothing is committed there without a click.
- **A milestone knows its place** (`in_folder`) and its plan (`plan`), so several requests on one branch do not wait for each other. (Changed by D115: every request lands in the folder.)

## D115. One way for all work, and Lodestone says what it understood
This replaces what was left of D113.

Understanding a request:
- **Nothing starts before the user saw the steps.** A small call without tools (`understand.md`) says what is asked for. The user corrects it with a sentence, answers its one question, or starts it. Who knows the way can still choose it at once, without that call.
- **Lodestone checks the answer** (`understand.rs` in the domain) and gives it one form: each step must quote words of the request, a branch must exist, and only words allow no change of files.
- **Steps of git are buttons.** Commit, get, push, merge and pull request that a request asks for are shown. None runs by itself, and none follows from another.
- **Work without code is a task of the way `answer`.** Its session can only read. It ends with a text, not with a commit, and nothing comes into the folder.

Merges that do not fit:
- **A merge is a draft until it is finished.** The folder and the branches are as before. The draft is kept in the database, so it waits after a restart.
- **The user decides each place:** one side, the other, both, own words, or what Claude Code suggests. The suggestion decides nothing. Claude Code sees no place that may hold a secret.
- **The checks of the project can run on the merge before it is finished,** in a folder of its own.
- **One draft for each project.** Another merge is refused while one waits, because its decisions would be lost.
- **A merge can be taken back** until some remote branch has it, like a commit.
- A merge that was begun in a terminal is only told: it must be ended there.

One way:
- **All work lands in the folder of its project, not committed.** Plans, single tasks and changes in several projects. There is no branch that collects commits of Lodestone, and no list of finished plans that wait for a merge: the line at the top says the next step.
- **Plans from before** that made commits keep the branch with them, and their open tasks wait until the user is on it. Others go on with the branch that is checked out.
- **A change in several projects** lands in each project's own folder. "Roll back" takes it out there, and "Undo rollback" puts it back.
- **Work that waited for its branch comes by itself** when the user is back on it, but only exactly as it was checked. When something else changed the same files, it needs the user.
- **Facts about a project are shown with their source,** and what the user says counts more. Rules that Claude Code finds in files need a quote that is really there, and the user takes each one.
- **A branch is merged as new as it is.** What only this computer has counts, and what only the remote has too. When both have commits of their own, or the branch that gets them is behind the remote, nothing is merged and Lodestone says what to do first. Leaving out commits without a word would lose work.

## D116. The website is a project of its own in this repository, and is compared with the app
- **Built with Astro.** It makes plain HTML, so the texts are there without scripts, for people and for search engines. The few scripts are our own TypeScript. A UI framework would add weight and give nothing here.
- **In this repository, in `site/`,** so one commit can change the app and what the page says about it. It has its own packages and lock file: the app's install does not change.
- **The build writes only what is true.** It asks GitHub for the newest published release. Without one the page says "in development". An error ends the build, so a page with a release is never replaced by one without.
- **Colours and the logo's movement are read from the app.** Borrowed words, numbers and signs are listed with their source file, and a test looks each one up. It runs with every change, also when only the app changed. Reading the words from the app at build time was the other way: it would tie the page to how the app's code is written.
- **Whether a sentence is still true, no test can say.** That is a [rule](../development/rules.md) for whoever changes the app.
- **It publishes only from `main`, and only when the variable `SITE_LIVE` is `true`.** The release starts the build by itself, because GitHub starts nothing for a release that a workflow made. A daily run is the safety net.

## D117. The library reaches a session without files in the project
Some people keep the rules for several repositories in the folder above them, and do not want them written into each one. This changes D57, D59, D60 and D62.
- **Lodestone gives the library to each session itself.** Nothing is written into a project, nothing has to be committed, and a change counts from the next session on.
  - `CLAUDE.md`, `AGENTS.md`, rules without paths and the order: `--append-system-prompt-file`.
  - A rule for certain paths: the hook of the guard says it after the first tool that uses such a file, once for each agent, and again after the session was compacted.
  - Skills, agents, commands and hooks: a plugin for one session (`--plugin-dir`). A hook finds its scripts there.
  - Documents, templates and requests: a folder of Lodestone (`--add-dir`), with their places in the text.
- **Measured with 2.1.358.** In a worktree, of the files above it only `CLAUDE.md` is read: not what it names with `@`, no rules and no skills. A folder of `--add-dir` brings skills, but no instructions and no rules. So neither
  of them is enough.
- **Writing the files into a project is a choice now,** for people who open Claude Code there without Lodestone. A project that has them is not told twice. What somebody changed by hand there wins, and an older file does not.
- **Library > Projects says which project gets what,** with a tick for each item and project. "Used by" in an item is the same choice. A tick counts from the next session on.
- **The paths of a rule can begin one folder above the project:** `api/src/**` is `src/**` in the project `api`. People who keep rules above several projects write them so.
- **Plans and research are told the rules too,** but not those for certain paths. Reviews are not: they look at the acceptance criteria.
- **Not yet:** `lodestone claude`, a session of the user's own, gets nothing of the library.

## D118. The plan of a workspace task is changed by talking about it, or by hand
Before, only the request could be changed, and the whole plan was made anew.
- **"Change this plan":** what the user writes goes to Claude Code with the request and the plan as it stands (`revise.md` around `changes.md`). It gives the whole plan again, changes only what was asked, and says what it did. A question gets an
  answer and changes nothing. Measured with the real Claude Code: the other words stayed the same.
- **It is a new session each time,** not one that goes on: the plan can have been changed by hand meanwhile, and what was said before is in the plan already.
- **What was said stays with the plan** (`change_set_talk`). "Plan it again" makes a new plan and forgets it. When a change fails, the old plan stays, and the words stay in their field.
- **"Edit" at each task** opens the editor that approved tasks have. The checks are those for a planned task. A plan that changed since it was read is not overwritten.

## D119. One branch for a workspace task, and finished work can move
It is easy to start a workspace task on a shared branch, and to see only afterwards that it needed one of its own. This adds to D113 and D114.
- **"Work on" beside "Approve"** chooses one branch for all projects of the plan. Where it is there, the work goes on in it. Where it is not, it is made from the branch that the project starts from. All projects or none: when one refuses, the others go back.
- **"Move to another branch"** takes what is not committed along: in the git menu, beside the commit on a shared branch, and in Review for all projects of a workspace task. It is a `git switch`, so git refuses when something would be lost. It uses no tokens and commits nothing.
- **Work that is not committed belongs to the branch that is checked out,** because the files are there. So the plan follows, also when the user switches in a terminal, and "Roll back" still works. What counts as proof is a file in the folder that is just as the task left it.
  When Lodestone itself moves the work, a file that the user changed since is enough. Work that is committed stays with its branch.
- **Not while a task works:** its work is for the branch that it began on.

## D120. The first releases are alphas, and the version is in one place
- **`0.1.0-alpha.1` is the first one.** The word after the `-` says how finished it is: the app shows it beside the logo, and GitHub makes a pre-release of it. It works on Linux and with Claude Code only.
- **The version is only in `Cargo.toml`.** A tag that says something else is refused.
- **GitHub builds the packages, tries them and publishes them.** The tag is a person's decision; everything after it goes by itself, and nothing is public when a step fails. At first a person tried a draft by hand: that took hours, a full disk and the same scripts each time. A tag never moves, and the files of a release never change: a mistake gets the next version ([releases](../development/releases.md)).

## D121. The licence is Apache-2.0
Everybody may use, change and pass on Lodestone, also in a company, and gets a patent licence with it. What Lodestone brings along must fit this licence, so a dependency with another or an unclear one needs a person's yes first.

## D122. The user's programs do not get the environment of the AppImage
An AppImage points `PYTHONHOME`, `LD_LIBRARY_PATH`, `GTK_PATH` and more at its own libraries, and everything that it starts gets them too. In a real task no Python test could run.
- **`lodestone-env` takes them away** from Claude Code, git, the checks of a project, editors and terminals. A path list loses only the parts inside the AppImage, so what the user has set stays.
- **Who gives a program a changed variable starts from `var_of_the_user`,** not from `std::env`. In `0.1.0-alpha.1` the `PATH` of Claude Code still begins with the AppImage's folders, because this was forgotten there. Only Lodestone's own
  programs are in them, so it does little harm.

## D123. One line installs Lodestone on every Linux
- **`install.sh` is at the root of the repository,** and the same line installs and updates. It takes the `.deb` with apt, the `.rpm` with dnf or zypper, and the AppImage everywhere else or when asked. `--remove` keeps the data.
- **Root only for packages,** and it says so before. The AppImage is for one user and needs neither root nor FUSE.
- **Every download is compared with its SHA-256 sum** before anything is installed. An update keeps the kind that is there.
- **No package repository yet,** so apt and dnf do not update Lodestone by themselves. The user runs the line again.

## D124. The website has its own address, and follows the releases
- **It is <https://lodestone.alishahidi.net>,** on GitHub Pages, built from `site/` in this repository. It is apart from the owner's own website.
- **It says "In development" until a release is published,** and is then built again by itself with the new files. So it never offers a file that is not there.
- **It is public only while the variable `SITE_LIVE` of the repository is `true`.** A copy of the repository publishes nothing by accident.

## D125. GitHub does the routine work
- **CI is several jobs side by side,** so that a mistake shows after minutes. "All checks" is their sum, and the only name that a rule needs to know.
- **Dependencies are watched:** cargo-deny in every run, and Dependabot once a week. An update waits seven days, because a bad version is mostly found in the first days.
- **`scripts/release.sh` is the only command of a release,** and it asks before it pushes. No bot writes the changelog: it is for users, in words for them.
- **A bot closes an issue only when its reporter did not answer a question** for four weeks (`needs info`). It never closes one because it is old: a report stays true when nobody had time for it.

## D126. The app says that there is a newer version, and installs nothing
- **It asks only after a yes.** One question at the first start, also after an update from an older alpha. GitHub sees the IP address, so this is the user's decision. The switch and "Check now" are in Settings.
- **Once a day, and an hour after a failed try.** The last answer is kept in the app settings, so an open window that looks each hour mostly reads only that. A question is one compressed request of a few kilobytes, without the version or anything about the user.
- **The `curl` of the system asks.** `install.sh` needs it too, and the app gets no TLS library for one request. It reads no `.curlrc`, so a name or a password in there is not sent.
- **It names the version that `install.sh` takes:** the newest final one, or the newest pre-release while there is no final one. The link is built from the version and not taken from the answer.
- **The user runs the update.** The dialog has the command for the kind that is installed. A package needs root, and an app that replaces itself is a risk that an alpha does not need. A program is from an AppImage when it lies inside `APPDIR`: that is also right when it runs unpacked, and for a package that was started from a terminal that is an AppImage.
- **Quiet:** one line in the sidebar. "Skip this version" hides it until the next one.

## D127. More links are found, each with its line and how sure it is
Links that were really there were missed. In one case the project used the library only on a branch that the team shares, and not yet on the one that was checked out. In the other the two projects knew each other only by the name of a service. This changes D74.
- **Build files of shared branches are read too:** the main branch and names such as `develop` and `staging`, here and at the remote, as far as they are on this computer. Git reads them, without a checkout, a hook or the network. The branch of one person can hold anything, so it is not read. At most four branches and 500 files, and only what they use.
- **Spring Cloud Config:** a project says its `spring.application.name` and uses a config server, and another project has a file with that name. The name alone is not enough. The link is called "Shared settings", because D138 made it one case of many.
- **Services called by name:** a Feign client, `lb://name`, or `http://name:port`, when exactly one project has that name, from Spring or from a compose file that builds it. Names such as `app` and `gateway` belong to nobody. A call in the settings of a service is a call of that service, not of who keeps the file.
- **Properties in a Maven name** are read from the same file.
- **Each reason names the file and the line,** and says how sure it is: "sure" when the files name the other project's thing itself, "likely" when only a name or another branch speaks for it. A suggestion stays one until the user keeps it.
- **More than three packages of one project are one suggestion.** Nobody wants to decide about each part of a library that comes as a whole.

## D128. The app has its own menu for the right mouse button
- **The menu of the webview never comes.** "Reload" and "Back" mean nothing in a desktop app. Where nothing can be done, nothing opens.
- **One menu for the whole window** (`ContextMenu.tsx`), with the look of the "..." menus. The Menu key and Shift+F10 open it at what has the keyboard.
- **A row offers what its "..." button or its screen offers.** Both are made from the same list, so they cannot differ. The dialogs of a task are not in its row, because rows move while the work goes on.
- **The webview itself cuts, copies and pastes** (`text_edit`). A page may not read the clipboard without a question. This uses `webkit2gtk`, which Tauri brings along already.

## D129. The library is changed in one place, also in the user's own words
"Apply" once wrote many files into projects of somebody who did not know what it does.
- **"Apply" is called optional and says what it does:** that it is normally not needed, which projects and how many files, and how to undo it. No project is ticked at the start.
- **"Tell Lodestone what to change" stands above the items.** The words become an entry of the Inbox (`wish`), with the review that the Inbox has. Nothing is saved before the user accepts it.
- **It has a prompt of its own** (`wish.md`). For the Inbox, material is never an instruction. Here the user's words are the instruction, and the library is the material. "This rule" is the item that is open.
- **A whole item is not deleted this way.** The bin does that, with its question.
- **No watcher for the folders of projects.** The library is where rules live. Drift shows what changed elsewhere, when the user looks.

## D130. Rules in the folder above a project are offered
Some people keep `CLAUDE.md` or `.claude` in one folder above several projects.
- **The project shows a line about them,** and "Look at them" opens the review that every folder has. Nothing is taken without a yes. "Not now" is kept, and Library > Packs still lists every such folder.
- **The nearest folder with rules counts.** The home folder does not: every session reads `~/.claude` by itself.
- **What was taken is a source like any other,** with "Update" and "Remove".

## D131. How much moves is the user's choice, and a sign of work never stands still
A desktop can ask for less motion without its user knowing it. Then the spinner stood still and the app looked frozen, and the website had no motion and no button for it.
- **One place decides** (`lib/motionChoice.ts`): the choice in Settings > Motion, else the computer. The styles read it from `<html data-motion>`, not from a media query of their own.
- **With less motion nothing changes its place.** Spinners, grey shapes and the last mark of a tape fade softly, because a still one says something false.
- **The website still follows the system first,** but its button is always there, and the visitor's choice counts more and is kept.

## D132. A run without a task says what it does too
- **The window reads the log of the run,** as for a task. Before, the planner told every word and nobody passed it on. Progress events only carry the id of the run, so there is one reader and nothing is kept twice.
- **The four newest lines stand there in plain words,** and the whole log on a click, also after the run, after a failure and after the window was loaded again.
- **After 30 seconds without a line it says that it still works.** Claude Code does not write down its thinking, and Lodestone does not invent any.
- **Reading a request can be stopped,** like planning.

## D133. A request with several parts is worked through step by step
"Merge staging into this, tell me what changed and if it is safe, and test it" was three things to do by hand, in three places.
- **One Start runs every step that stays on this computer,** in order. A commit, a push, a pull request, and a merge into a branch that the team shares always wait for a click of their own.
- **The steps are a list that Rust makes** (`walk.rs`, `steps_of`) from what was understood. Claude Code does not choose what runs.
- **A request has a page and a place in the list,** also after a restart. One that nobody works on any more is shown as stopped, and can go on.
- **What waits for the user is where the other such things are:** Home, Live, the sidebar and Ctrl+J.
- **One change alone stays a task.** A page with one step would only be a way to the Board.

## D134. A merge is made and tested before its branch gets it
- **The merge is a commit on no branch** (`prepared.rs`), held by a ref below `refs/lodestone/prepared/`. Until it lands, no branch, file or index changes.
- **It lands only on the commit that it was made for.** When the branch moved meanwhile, the merge is made and tested again.
- **"Safe" is never promised.** The answer is Ready, Look at this first, or Not ready, each with its reasons, and with what nobody looked at. Git counts the files, the project's own commands test, and Claude Code only gives an opinion about the change.
- **A test that failed is run on the branch as it was too,** so the user sees whether the merge broke it.

## D135. Documents are the Markdown files of the project
- **No copy in the database.** An editor, git and Lodestone see one text. A save names the text it began with, and never takes the place of a newer one.
- **Layouts and rules are documents too,** in `.lodestone/layouts`. `RULES.md` there counts for every document that Claude Code writes.
- **Claude Code writes documents as a task,** with the review and the checks of every task.
- **Rules without an AI find what a reader stumbles over:** no title, places that are not filled in, links that lead nowhere.
- **PDF comes from the print dialog of the desktop.** It needs no new dependency and makes every script right, Persian too.
- **A project has eight tabs now** (D111 had fewer): requests and documents belong under none of the others. Since D147 there are six, and the rest are places in the sidebar.

## D136. What belongs to a message is found, and says why
Somebody who writes "merge staging into this and tell me if it is safe" should not have to know that the settings are in another project.
- **Rules first, then Claude Code.** `detect.rs` finds the project, its links, branches, items of the library and the wish for a document while the user writes. It costs no
  tokens. What it found is told to Claude Code with the request, and the answer can only choose from that list. A project or an item that was made up is left out. A branch that was
  made up is asked again, because it changes what happens.
- **A name that is an everyday word needs words around it.** "test it" is no branch, although many projects have one called `test`. A name with a sign or a number in it counts everywhere.
- **Doubt is offered and not used.** A link that is only likely is there, but off.
- **Links are looked for by themselves** (`link_watch.rs`), when a project came or a build or settings file changed, at most every five minutes. This changes "only when the user asks"
  of D74. It still reads only files of this computer, and a link that was found stays a suggestion: it may be read, but only a kept link gets messages (D76).
- **One step far.** The projects of the linked projects are not looked at.
- **No new placeholder.** The lists are part of `state`, so a user's own `understand.md` keeps working.

## D137. What is asked about a merge stays with the merge
- "Merge staging, tell me if it is safe, test it, and write a document" lost its look at what can go wrong, because one step that changes files took every question away from the merge.
- **A question or a test belongs to the merge unless files are changed between the two.** A test after a change and before the merge is about the change. And whoever asks for words always gets the look before the merge lands, wherever they stand.
- The verdict only counts steps of the merge. A test of the work before it says nothing about it.

## D138. Lodestone is for every kind of project
The first example of a linked project was a config server of Spring. A user of Node, Python, Go, Rust, PHP, Ruby or .NET has the same question with other files.
- **The question is general, and each tool is one line of a table.** `fits.rs` asks which names the change needs from outside, and whether the other project sets them. How a language
  reads a name and how a tool sets one are patterns there. A new one is a pattern and a row in its test.
- **What it does not know, it does not say.** A tool without a pattern gives no result, and never a wrong "missing". For a route, no match is always "unclear".
- **A folder or a file with the name of a project, such as `k8s/billing-api.yaml`, is a likely link.** Only the name speaks for it, so it is offered and off.
- **Words for people name no product:** "Shared settings", not the tool that reads them. Examples in prompts, tests and texts come from several languages.

## D139. A merge is compared with the linked projects, by rules
- **It has a step of its own, right after what changes.** The look at what can go wrong comes later, so Claude Code is told what the rules found and can say what breaks without it.
- **Only names, files and lines are kept.** A value is never stored, shown or sent, also not one of a file with an environment. An example file (`.env.example`) sets nothing.
- **The place counts.** What comes from `staging` is looked up in the files for staging, and one that is there only for another place is missing.
- **No session gets the folder of a project that keeps settings.** Rules read it, and other linked projects are read with their secret files closed.
- **"Add it" makes a task in the other project** that writes the name and leaves the value to the user.

## D140. A document is a step, and a talk is a request without steps
- **Whoever asks for a document gets it as the last step before the clicks of the user,** written from what the other steps found. Its path is chosen by Lodestone, in `docs/releases` or
  `docs`, and never one that is taken. Before, it was a change among others, and nobody knew where it was.
- **A talk is kept like a request.** It has a page, stands in the list and can be asked further. That needs no new table, and nothing that was said is lost when a window closes.
- **"Do this" puts an answer into the box and starts nothing.** The words can be changed, and Claude Code is told what was said before.

## D141. One box, and everything else stays
- **Home and a project have the same box.** Every other screen, tab and button is still there: the box is a shorter way and not the only one. It only took the place of the small box on
  Home, which had led to the project first.
- **The window decides by plain rules what a message can be** (`intent.ts`): work, a plan, status, cost, a rule, stop, go on. This is in the window and not in Rust because it only
  chooses which card is offered. It runs nothing, costs no tokens, and "I mean something else" gives the words to Claude Code. In doubt it is work.
- **Four ways, chosen once and kept:** Ask first, Just do it, Only answer, Just talk. "Just do it" still stops at a question, and at everything that only the user clicks (D133).
- **What was found stands below the words, with its reason.** Taking a project away counts for the next message too.
- **The whole prompt can be read, changed and copied** before the start. The page shows the user's own words, and the prompt below them.
- **Requests has a screen for all projects,** with the words that were never sent. Open requests are in the sidebar on every screen.

## D142. The branch in the box counts, and a merge can be wanted in two projects
Somebody stood on `staging`, chose `feat/push` in the box and asked to merge staging into "this branch", also in the project with the settings. They were asked which branch they mean.
- **The chosen branch is "here" everywhere:** Claude Code is told so, and Rust takes it for the merge whatever the answer says. Only a branch that the words name counts more.
- **The same merge in another project is a request of its own,** begun by the same Start. Each repository has its own tests, its own state and its own click.
- **The user chooses the branch there.** One with the same name is chosen already. It is never guessed, and Claude Code does not ask for it.
- **In the other project it is only merged and tested, and no session reads it,** because it often keeps settings (D139).
- **What Lodestone does not do is not promised:** another change in another project is a workspace task, and the card says so.

## D143. A merge does what its line says, and lands by itself only when nothing speaks against it
A review found that a merge could go into a branch nobody chose, and could land although something had been found.
- **One line says "develop → feat/login" before the start.** Rust makes it with the same rules as the merge, and the window sends it back at the start. When another branch was checked out
  meanwhile, nothing begins. A merge always shows its line first, also with "Just do it".
- **A new branch that was chosen is made for the merge,** without a checkout. When the words name another branch, or the new one has nothing to merge, a sentence says so before the start.
- **Everything that was found waits for a click,** also a missing setting, a migration or no test, and also when nobody asked "is it safe?". Before, only an asked opinion was waited for.
- **In a second project a merge always waits,** because nothing there was looked at but the tests.
- **"Tested" needs a test command.** Installing and building alone is "built, but not tested".
- **A test without a merge is about the folder as it is,** with what is not committed: a commit on no branch holds it for the test. A test of the last commit would miss the correction
  that was just made. Each request has a test folder of its own, because two can test at once.
- **A changed prompt is read again before the start,** because the steps come from the words that were read. The changed words come into the box, so they are not lost.

## D144. The talk is the place where work happens
The user chose the design "the living line": a request had been a page with steps, and what came after it began somewhere else.
- **Every message that follows another belongs to the same talk.** It knows what was said and done before, up to 6000 characters. A talk is one line of points: it leaves the branch for a safe copy, and comes
  back only when the branch has the work. The picture says what is true: before the click the line does not return.
- **"Another way from here" leaves the first way as it is.** It is a new message after an earlier one, and nothing is thrown away.
- **What the talk is about stands beside it:** the branches, the change, a conflict, the plan or the document. In a window under 1100 px it covers the talk, and only when the user opens it.
- **A clear small change begins without a card,** with Stop and "Take it out again". A merge, several projects and a real question still show the card first.
- **Words that are written while it works wait,** and are sent by themselves only when the page saw the work end. After a restart they stand there, and the user sends them.
- **The first page says what waits,** and then what could be next: new commits of the target, and files that are not committed. "Later" puts one aside for twelve hours. It is a note in this window only.
- **The old Home is now "Overview",** until its parts have a better place. No screen went away.
- **Half written words are kept on the disk,** also of documents, links, rules and workspace tasks. Not kept is what can hold a secret: the Inbox, and items of the library with fields for keys.
- **A merge into the branch that is checked out says before the start that files are not committed.** Before, that came after the look and the tests, which then ran twice.

## D145. Code and branches are places to work, and not only to look
The page Code showed a long patch and a form for the commit. For anything else the user went to an editor or a terminal.
- **Lodestone is no editor.** It shows files, changes and small edits, and one button opens the real editor at the line. So there is no library for an editor, and colours come from a few rules that hold for most languages.
- **Nothing is written over something newer.** Saving, "Put it in" and "Take this part out" say which text they mean, and are refused when the file changed on the disk meanwhile.
- **Everything that is written can be undone.** What was there before keeps a name in git (`refs/lodestone/left/files`), and no file is copied elsewhere. A file that may hold a secret by its name is not written at all, because a
  secret must not come into git.
- **"Looked at" belongs to a change, and not to a file.** When the change is another one, the file has to be looked at again.
- **A note finds its line again by the text of the line,** because numbers move. Notes of the user and of Claude Code are the same kind of thing. All of them together begin a talk.
- **"Change it now" shows the lines first.** Claude Code gets the file, the lines and the wish, and no tools. It writes nothing.
- **A merge can go on without the network.** When the remote does not answer, or both sides have commits of their own, the user can say "Use what is on this computer". It is never done by itself.
- **A branch that gets a merge is brought up to date first,** without a checkout, when nothing of this computer is lost by it. Before, the user had to switch to it.
- **A branch that only the remote has is a branch like the others.** It comes to this computer when somebody switches to it, works on it or merges it.
- **A merge that a request waits for is ended by the request,** so nobody goes around its look and its tests by the page Code.
- **A merge that is there already is still looked at and tested,** when git knows by which merge it came. Somebody asked "is it safe?", and "there is nothing to merge" is no answer to that.
- **"I did it" for a push is looked up in git.** Leaving the step out needs no look.
- **Tasks and shared branches keep their branch name:** a branch with tasks on it cannot be renamed.

## D146. A link shows every use behind it, and says only what is known
A link said "calls its API" and nothing more. Whether a change breaks the other project was found out in the other project.
- **Behind each link stand its uses:** the route, the package, the event or the setting, the line that uses it, and the place of the other project that has it. They are read from the files by rules, without Claude Code, and kept.
- **"Does not fit" is only said of what was there at an earlier look and is gone.** Everything else that was not found is "not sure", because a rule that reads files does not know every way to write a route. A wrong alarm costs more
  trust than a missing one.
- **A setting is missing only when the code needs it.** One with a default, one that is commented out, one that a tool gives by itself, and an empty value are each told apart.
- **The page Code warns before a commit, and forbids nothing.** The user can know better, for example when the other project is changed next.
- **"Fix it" begins a talk in the project that uses it,** with the line and what was there before. The project that answers is not changed by it.
- **A link that nobody looked at is looked at when it is opened.** There is no watcher for the folders.
- **A message between projects opens beside the list,** and its project can act on it at once, as a talk of its own. Before, only the next task heard it.
- **The library has one box, and it changes the library.** A second box below it, for anything else, made nobody sure which one to use. An item is saved with a button, and not while it is typed, because every session reads it from
  that moment on.

## D147. Every page is a place, and nothing that was typed gets lost
The pages of a project were eight tabs below a git line, a title and up to four yellow strips. The button to begin stood below the fold, and what was closed was hard to find again.
- **A page has one line with its name and its buttons, and below it only its content scrolls.** Code, Branches, Board and Documents are in the sidebar, so a project page has only Overview, Requests, Plan, Usage, Library
  and Settings (D111 and D135 had them as tabs). Every old address still works.
- **What needs the user is one line on a project page,** with the names in it, and opens to the buttons. In Live they stand open: there they are the content. The offer to take rules from the folder above is no warning, and
  stands under "Instructions in effect".
- **A task opens beside the board and blocks nothing.** Boards of one project and of all are the same page, as columns, list, order or time.
- **"All my work" has everything: talks, requests, tasks and what was typed and not sent.** A talk that is put away stays in a bin for 30 days. Only the user empties it earlier. A talk whose work goes on cannot be put away.
  Who writes in a talk that is in the bin, or lets it go on, takes it out. Its first part stays as long as another talk goes on from it. Unsent words of a talk that is deleted go into the bin of their own.
- **The one search looks into the words of talks, documents, files and drafts too.** A person remembers what they wrote, not where.
- **A guess is offered and never taken.** Words that are sent from the box below a page wait too when there is a guess. When the words are not clear, the usual button reads them, and the guess is a second, quiet one beside it.
- **Settings of the app and of the project are one page** with its parts at the left. Without a chosen part all of them stand below each other, so that a person can look through them.
- **A line of code is 24 px high.** Its number is a button, and a smaller one is hard to hit.

## D148. The website is the one of the newest release
This changes D116 and D124. The page was built from `main`, and a test makes its words follow the app on `main`. So from the first change after alpha.7 it told of buttons that the download did not have.
- **The page is built from the tag of the newest release.** Then the page, the app and the files that it offers are of the same commit, and nobody has to remember to hold a change back.
- **A correction of the page waits for the next release too.** That is the price. Publishing old words with new ones by hand would need two versions of each sentence.
- **When a release is taken back,** the page goes back to the version before by itself.

## D149. Nothing red gets onto `main`, and a release is no exception
- **"All checks" is required by a ruleset without a bypass.** `scripts/release.sh` pushed straight to `main` and waited for CI afterwards, so a red release commit stood there already. An
  exception for the owner would let every push of the owner through, and not only that one.
- **The release commit passes on a branch of its own first.** GitHub asks whether the commit passed, and not where, so `main` takes the same commit then.

## D150. Words that are on no disk are asked about before the window closes
This adds to D147. The Inbox and the box of the Library still write nothing to the disk, because a pasted text can hold a secret.
- **The window tells the core only whether there are such words,** yes or no, and never the words. Only the core can hold the window back, also when the window hangs.
- **"Close and lose it" is no yes to stop work** that began while the question stood there. That is asked again.
- **An open form without a change is no reason to ask.**

## D151. Made-up input is tried where strange text can do harm
- **`fast-check` (MIT) is a dependency of the tests only.** It tries words of a request, names of files, patches, and text that becomes a page. The first run found a name of a file that was cut inside a letter.
- **Secrets and branches are checked in Rust,** where it cannot reach. A second tool for that is a decision of its own.

## D152. A change after an answer waits for a yes
"Is the rate right? Then round it" answered, and changed the files in the same breath. Nobody could read the answer first.
- **A step that changes files does not begin by itself when an answer stands before it.** It says "The answer is above. Shall this change still be made?", with "Make the change" and "Leave it out". Without an answer
  nothing is asked. What was asked about a merge counts too: its answer is the look at the merge. A document does not wait: it is written from the answer and changes nothing else.
- **After tests of its own, a change begins only when they failed.** "Run the tests, and if they fail fix them" means that. When they passed, or when nothing was tested, it says so and waits. The price is one click for
  "run the tests, then add a rate": the steps do not say yet which of the two was meant. The tests of a merge are about the merge and do not count here.
- **The yes stands at the step** (`agreed`), so it is still there after a restart, and a change that could not begin is tried again without a second question. A yes counts only for the step where the request stands, so it is none to a merge that comes after it.
- **When tests run again, what was asked after them is taken back,** and asked anew when its turn comes.
- **A linked project that was not read makes the verdict "Look at this first"** (`unread`): its folder could not be read, or Claude Code did not get it because the user did not say yet that they trust it. What the session itself lists as not checked is told
  and holds nothing back, because every session names something.
- **Only a merge reads linked projects.** Everywhere else the window says "Named, but not read".

## D153. The box keeps the project, and shows what is large before it starts
This changes D141: "Do what is clear" started large work, and a name in the words took the place of the chosen project.
- **The project in the box stays.** One that is only named is added. Only words that begin with a project ("in web-app, ...", "web-app: ...", "در web-app ...") lead to it. The box says so, with a way back.
- **Something large is shown first,** with the plan as the main way and "Do it now, with checks" beside it. Rules in the window guess the size, in English and Persian. They can be wrong, so nothing is decided by them alone.
- **A press before the look-up is over waits for it.** When the words change meanwhile, it is dropped, because other words were not sent.
- **What a session found is told to the next message whatever became of its step.** A step that only waits for a click tells nothing. Of a long talk the first message and the newest finding always stay. Notes of steps that
  need the user go through `mask`, because the output of a test can stand in them.
