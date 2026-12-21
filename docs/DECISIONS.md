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
