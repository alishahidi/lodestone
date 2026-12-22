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
  counts run low; the final `result` event is authoritative and has the cost.
- `--json-schema` (checked with 2.1.355): the answer is in `structured_output` of the `result` event, and as text in
  `result`. It takes a second turn, so `--max-turns 1` is too low.
- The model that answers is not always the alias passed: count usage by the model names in the stream.

## Git

- `git worktree prune` also forgets the user's own worktrees when their drive is not there. Lodestone never calls it.
- A repository inside the project is only a commit id for git: the files in it would be lost with the worktree.
- A checked commit can be on the plan's branch while its task is not marked done, when Lodestone is killed in between.
  Recovery (6-5) has to look at the branch.
- `url.<x>.pushInsteadOf` does not change an address given as `pushurl`. Lodestone uses it only as a second guard.
- A new worktree has only what is committed: no `node_modules` and no `.venv`. The verifier installs the first, and uses
  the Python of the person's own folder.

## Toolchain

- tauri-specta `=2.0.0-rc.30` needs specta `=2.0.0-rc.29` (exact pins) and rustc 1.95.
  - Commands need only `#[tauri::command]`.
  - The specta feature for `serde_json::Value` is `serde_json1`.
- sqlx 0.8: there is no sqlx-cli here. `scripts/sqlx-prepare.sh` writes `.sqlx/` instead.
- SQLite: a transaction that reads first and writes later fails at once with "database is locked" when another one
  wrote in between; the busy timeout does not help. Every writing transaction in the store starts with
  `Store::begin_write`.
- Tauri ends the process without dropping anything: work for the end belongs in `clean_up` (`RunEvent::Exit`).
- If Lodestone itself is killed hard (`kill -9`, a crash), a run in progress is not stopped. Preventing that needs
  `unsafe` or a helper process; phase 6 decides, together with recovery.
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
  What must always happen belongs in `useMutation`; `mutateAsync()` reports every call.
- `ulid` 3 uses `Ulid::generate()`.
- TypeScript is pinned to `~6.0` because typescript-eslint 8 supports `<6.1`.
- Do not run `pnpm tauri dev` behind a SOCKS wrapper : it breaks the localhost dev server.
