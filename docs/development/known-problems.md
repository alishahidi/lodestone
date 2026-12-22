# Known problems

Surprises that cost time once. Add one when it happens; remove it when it is gone.

## Claude Code CLI (checked with 2.1.353)

- `--max-turns` is not in `--help` but works.
- `-p --output-format stream-json` needs `--verbose`.
- Without `--permission-prompts none`, a headless run can hang on a permission prompt.
- The user's own hooks and plugins load into headless runs (about 26k tokens each). `--setting-sources project,local`
  keeps them out.
- One assistant message spans several stream lines that repeat its usage: count usage once per message id. Live
  counts run low; the final `result` event is authoritative and has the cost.
- The model that answers is not always the alias passed: count usage by the model names in the stream.

## Toolchain

- tauri-specta `=2.0.0-rc.30` needs specta `=2.0.0-rc.29` (exact pins) and rustc 1.95.
  - Commands need only `#[tauri::command]`.
  - The specta feature for `serde_json::Value` is `serde_json1`.
- sqlx 0.8: there is no sqlx-cli here. `scripts/sqlx-prepare.sh` writes `.sqlx/` instead.
- `ulid` 3 uses `Ulid::generate()`.
- TypeScript is pinned to `~6.0` because typescript-eslint 8 supports `<6.1`.
- Do not run `pnpm tauri dev` behind a SOCKS wrapper : it breaks the localhost dev server.
