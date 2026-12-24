# Rules

For everyone who changes Lodestone, people and AI tools alike.

## Always

- Never loosen a test, a lint or a threshold to make it pass. Report it as failing.
- Prove a feature from real output: a test, a screenshot, a database row. A check must not trust what it checks.
- Never destroy user work:
  - Never commit to a project's main branch, and never force-push.
  - Never overwrite a file without a merge and a backup.
  - Deleting in Lodestone removes only Lodestone's records.
- No secrets in git, logs, the database, packs or context packets. No personal data in examples or tests: use
  invented names (Acme, `billing-api`).
- Who changes a word, a number or a feature of the app that the website shows changes `site/` in the same commit. `pnpm test`
  in `site/` finds the words and numbers that the site lists, but not a sentence that is no longer true.
- Simple code over clever code. No unused code, and no code for features that are not in the roadmap yet.

## Clean code

- A reader understands a function without scrolling. One function does one job.
- Names say what a thing is. Comments say why, not what. Every public item has a doc comment (`missing_docs`).
- Errors say what failed, keep the cause, and reach the user as readable text with details behind "Show details".
- The same code twice is a warning; three times is a mistake.

## Rust

- Crates depend downward only: see [architecture](../architecture/overview.md). `lodestone-domain` has no IO and no
  async.
- `unsafe` is forbidden. `unwrap` and `expect` only in tests.
- Rules and state machines get unit tests. Crashes, cancels, limits and recovery get integration tests, with
  `FakeRunner` instead of a real `claude`.
- After any SQL or migration change, run `scripts/sqlx-prepare.sh`.
- Tauri commands are thin: they check input, call a crate, and map errors to `AppError`.

## UI

- Strict TypeScript, no `any`. Types for backend data come only from the generated `bindings.ts`.
- Server data lives in TanStack Query. Zustand holds only short-lived UI state.
- Use the design system before adding a component. No new colours: every colour is a token from
  `styles/tokens.css`.
- A screen follows the [design](../design/README.md).
- Every screen handles its empty, loading, error and offline states. Status is always a word, never colour alone.
  Everything works with the keyboard.
- Every new command gets a handler in the browser mock (`src/mock/ipc.ts`) in the same change.

## Commits

- One finished step per commit, with a message as [Conventional Commits](https://www.conventionalcommits.org) describe:
  `fix(guard): refuse a push in a subshell`. The first line has at most 72 characters.
- Every commit passes every check (see [getting started](getting-started.md)).
- Commit messages describe the change only. They do not name the tools used to make it.
