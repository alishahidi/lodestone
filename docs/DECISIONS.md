# Decisions

Defaults and deviations from the spec, newest last.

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
