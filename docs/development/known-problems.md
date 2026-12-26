# Known problems

Surprises that cost time once. Add one when it happens; remove it when it is gone.

## Claude Code CLI (checked with 2.1.353)

- `--max-turns` is not in `--help` but works.
- `-p --output-format stream-json` needs `--verbose`.
- Without `--permission-prompts none`, a headless run can hang on a permission prompt.
- The user's own hooks and plugins load into headless runs (about 26k tokens for a "hello"). The runner passes
  `--setting-sources project,local` to keep them out. A run still uses about 20k tokens, nearly all cached: Claude
  Code's own instructions and tools.
- Some failures are a `result` with `subtype: "success"` and `is_error: true`, with the reason only in `result`.
- One assistant message spans several stream lines that repeat its usage: count usage once per message id. Live
  counts run low; the final `result` event is authoritative and has the cost. A run that is stopped or killed has no
  `result`: it keeps the low count (in a recording 22 output tokens instead of 164) and has no cost.
- `--json-schema` (checked with 2.1.355): the answer is in `structured_output` of the `result` event, and as text in
  `result`. It takes a second turn, so `--max-turns 1` is too low.
- The model that answers is not always the alias passed: count usage by the model names in the stream.

- Hooks (checked with 2.1.355): one that fails, or takes too long, lets the call through, unless it ends with code 2 or has
  `onFailure: "block"`. `disableAllHooks` in a project's settings also turns off hooks given with `--settings`, unless
  those say `false`.
- `--bare` (checked with 2.1.358): hooks given with `--settings` are not asked, and there is no `Write` tool. Anthropic's documents say it becomes the default of `-p` one day.
- `--permission-prompts none` keeps `--permission-prompt-tool` from being asked.
- Messages on stdin (checked with 2.1.356): after an `interrupt`, those that wait start a new round, although stdin is closed. Two
  that are read together are repeated with their texts joined: only the `uuid` says which is which.
- `.claude/rules` are read in the order of the disk, their fields are hidden from the model, and one with broken fields is skipped without
  a word (checked with 2.1.356, D57). The hook `InstructionsLoaded` tells which files were read and why, but not an `AGENTS.md` in every version.
- A run with `--resume` reports the cost of the whole session, but only its own tokens.

## Git

- `git worktree prune` also forgets the user's own worktrees when their drive is not there. Lodestone never calls it.
- A repository inside the project is only a commit id for git: the files in it would be lost with the worktree.
- A git that is killed leaves `index.lock` behind, and every later command there fails. Lodestone takes it away only in
  its own worktrees, before it removes them.
- `url.<x>.pushInsteadOf` does not change an address given as `pushurl`. For those Lodestone uses `insteadOf`.
- `refs/stash` is shared by all worktrees: `git stash pop` in one takes the entry of another.
- Submodules are empty in a worktree. Lodestone cannot work on a project whose build or tests need them.
- A Python environment with the project installed (`pip install -e`) imports the person's own folder. Lodestone puts the
  worktree and its `src` first in `PYTHONPATH`. Packages deeper in the folder (`packages/x/src`) are not covered.
- A session that writes an ignored file into an ignored folder that was there before it is not noticed.
- A new worktree has only what is committed: no `node_modules` and no `.venv`. The verifier installs the first, and uses
  the Python of the person's own folder.

- `git gc` does not look at the `refs/worktree/` names of other worktrees. What only they name is thrown away, unless the name has a
  reflog.
- A copied index hides a change of the same size in the same second, unless the copy keeps the time of the original.

## Toolchain

- tree-sitter can take gigabytes for a file of a few kilobytes, such as `a<a<a<` in Java. Never parse without the progress
  callback (`outline.rs`), and try such files only under `ulimit -v`.
- `claude --tools ""` gives a session without tools, and `--json-schema` still works.
- `pnpm exec` in a folder whose `node_modules` is a link to another checkout installs into that checkout, and its links then
  point to the wrong folder. `pnpm install --offline --frozen-lockfile` repairs it. In a worktree, call the tools with `node`.
- Vite starts only one dev server for a folder: close the real window (`pnpm tauri dev`) before the browser tests.
- Run the UI tests before the compilers, not at the same time: their short waits fail on a busy computer.
- tauri-specta `=2.0.0-rc.30` needs specta `=2.0.0-rc.29` (exact pins) and rustc 1.95.
  - Commands need only `#[tauri::command]`.
  - The specta feature for `serde_json::Value` is `serde_json1`.
- sqlx 0.8: there is no sqlx-cli here. `scripts/sqlx-prepare.sh` writes `.sqlx/` instead.
- SQLite: a transaction that reads first and writes later fails at once with "database is locked" when another one
  wrote in between; the busy timeout does not help. Every writing transaction in the store starts with
  `Store::begin_write`.
- Tauri ends the process without dropping anything: work for the end belongs in `clean_up` (`RunEvent::Exit`).
- On Windows, a run goes on when Lodestone itself is killed hard. Elsewhere a watcher ends it (D34).
- Linux: a test that writes a script and runs it can fail with "Text file busy", because a program started by another
  test at that moment inherits the open file. Write scripts with `write_program` (`lodestone-runner/tests/common`).
- user-event does not submit a form on Enter when its button is outside the form, as in our dialogs. A real browser
  does: click the button in unit tests, and test Enter with Playwright.
- Claude Code runs the hooks and the `apiKeyHelper` of a project's `.claude/settings.json` also with `-p` in plan mode,
  without asking for trust. `disableAllHooks` does not stop `apiKeyHelper`. Only `--setting-sources ""` stops both.
- Claude Code in plan mode writes a file to `~/.claude/plans`, outside the project. Without its `Write` tool it tries the
  same with a shell command. Planning therefore does not use plan mode (D29).
- A connection that fails is a `system` event `api_retry` (checked with 2.1.355), with `error_status: null` when there was
  no connection at all. One that drops in the middle of an answer may give no event: only the time goes on.
- TanStack Query: a callback given to `mutate()` is skipped when its component is gone or `mutate()` is called again.
  What must always happen belongs in `useMutation`; `mutateAsync()` reports every call. A refetch in `onSettled` can take the component away first,
  so this fails only now and then.
- TanStack Query: a fetch that is still on its way overwrites what `setQueryData` wrote. Call `cancelQueries` before it.
- After a click that brings a new button to the same place, the second half of a double click hits that one. Ignore `event.detail > 1` there.
- `emulateMedia({ colorScheme })` does not change the theme in the browser tests, because the stand-in is set to dark. Use `showTheme` in `e2e/page.ts`.
- The guard lets sessions write to the computer's temporary folder, and test projects stand there. A test that needs a
  question uses `CARGO_TARGET_TMPDIR`.
- Some UI tests wait one second for a button and fail while Rust compiles beside them. Run them before compiling. When
  something else keeps the computer busy, `pnpm exec vitest run --maxWorkers=3` in `app/ui` is slower and steady.
- `ulid` 3 uses `Ulid::generate()`.
- TypeScript is pinned to `~6.0` because typescript-eslint 8 supports `<6.1`.
- Do not run `pnpm tauri dev` behind a SOCKS wrapper: it breaks the localhost dev server.
- In a worktree on another disk, such as `/tmp`, `pnpm install --offline` looks in an empty store. Give it the usual one:
  `--store-dir ~/.local/share/pnpm/store`.
- `/tmp` can have a quota that a Rust `target` folder fills ("Disk quota exceeded"). Set `CARGO_TARGET_DIR` to another disk there. After it
  moved, the tests of `lodestone-hook` need a new build: the path of the program is compiled in.
- Claude Code does not notice after `--resume` that files changed on disk. An unknown line for `--resume-session-at` ends with exit code 1 and
  names a new session that does not exist: never keep that name.
- `git worktree list` can fail while git makes another worktree of the same project. Look again after a moment, as `open_folder` does.
- With `feature.manyFiles` a copy of an index shares a part with its original, and changes are not seen. Lodestone sets
  `core.splitIndex=false`.
- Two branches of a React condition with the same component in the same place share its state: the field for "Headers" showed the old "Arguments". Give
  each its own `key`.
- react-router changes the address in a transition: for a moment the old form is still there. A browser test waits for the new form before it types.
- For the same reason a form must not open its own item again when a save ends: the user can be on the way to another one, and would be brought back.
- Radix gives Esc to the dialog below for a moment after another one opens over it. `Dialog.tsx` refuses it there, and a browser test
  presses the key again until the dialog on top hears it.
- TanStack Query: two queries of one `invalidateQueries` come back one after the other. Between them a screen can see new links with old projects, and take a component away for
  a moment, with its keyboard focus.
- A text in sqlx that comes from a subquery can be null, also when its column cannot: write `AS "text?: String"`.
- A UI test that shows one screen without the frame does not hear `workChanged`. Call `useFollowWork` in the test, as the frame does.
- A browser test that presses buttons with the same name in one dialog after the other can press the old one twice. Wait for each dialog by its own name, as `trustAll` in `e2e/page.ts`.
- The shared D-Bus connection of `gio` ends the whole process when the bus goes away. Notifications use a connection of their own.
- Two rows written in the same millisecond have ids in any order. Sort by the time and then by `rowid`, not by `id`.
- The tests of the keyboard press Tab after a box and expect what sends its words. A new button beside a box belongs above it, as "Attach" does.
- A program that is started in another folder must get whole paths: a relative `--data` once gave "Git could not be started: No such file".
- `git add` fails when a path that git ignores is left out by name (`:(exclude,literal).env`). Leave out only what git does not ignore.
- A dialog hides the screen behind it from a screen reader, but not a part with `aria-live`. An empty one that is always there leaves the screen half open.
- `--safe-mode` and `--bare` of Claude Code switch hooks off and win over `CLAUDE_CODE_SAFE_MODE=0` and `CLAUDE_CODE_SIMPLE=0`.
- A box for writing cannot keep a piece of code apart, so `rate()` in a Persian line shows its brackets on the other side there. Everywhere else code has its own direction.
- `git rebase` drops a commit that became empty, and `HEAD` is then the commit below it. Use `--empty=keep` where the commit itself is needed.
- `git add` on a copy of the index skips files with `skip-worktree` or `assume-unchanged`, so an edit in them is not seen. `git ls-files -v` tells which these are.
- `inbox.spec.ts` "keyboard alone" can fail on a busy computer after "Read and propose": it waits a fixed 400 ms for the next screen. Alone it passed 16 of 16.
- GNOME with `enable-animations` off tells every program to use less motion, browsers too. Look there first when "nothing moves" on one computer only.
- The logs of GitHub Actions come from another host that some networks block. `scripts/ci-run.sh` repeats the end of a failed Rust check as annotations, which `gh api repos/OWNER/REPO/check-runs/ID/annotations` can read.
- A method on `Git` itself hides one with the same name of the trait `Vcs`, and its callers then fail far away. Look for the name in the whole repository first.
- `Git.as_shared` gives the name of a branch and not its commit. Comparing the two made every prepared merge look out of date.

## Dependencies

- **`chrono` has no maintainer any more (RUSTSEC-2026-0543).** Nothing in it is known to be wrong. `jiff` can take its place in `lodestone-budget`,
  `lodestone-library` and the app.

It is named in `deny.toml`, so CI lets it through. Take it out there too.
