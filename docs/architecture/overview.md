# Lodestone architecture

Lodestone is a Tauri 2 desktop app. A Rust core (Cargo workspace) drives the local `claude` CLI headless; a React UI shows and controls everything.

## Crates (dependencies point downward only)

```
lodestone-domain        pure types, state machines, plan checks (no IO, no async)
   ↑
lodestone-store         SQLite (sqlx), migrations, repositories, event log
   ↑
lodestone-git  lodestone-runner  lodestone-context  lodestone-budget
lodestone-guard  lodestone-files (careful reading and writing in a project's folder)
lodestone-env           the environment for programs that Lodestone starts (below git and runner)
lodestone-links         finds how projects depend on each other, from their files
   ↑
lodestone-library       the library of a workspace as the files that Claude Code reads, and their way into a project
lodestone-mcp           Lodestone's tools for a session: an MCP server
lodestone-planner       planning runs: prompts, checked answers
   ↑
lodestone-inbox         what somebody drops, and the proposals that are made of it
lodestone-orchestrator  scheduler, task loop, verifier, retries
   ↑
app/src-tauri           thin shell: commands + events
```

Binaries: `bins/lodestone-hook` (Claude Code hook handler) and `bins/lodestone-mcp-server` (stdio MCP server), started by Claude Code
for each session that works on a task, and `bins/lodestone`, with which the user opens a task in a terminal. They are looked up next to the app, and the packages put them there.

## The way of the library

1. **In:** an item is written on the Library screen, or comes from a source: a folder, a git address, or Lodestone's own skills in `skills-builtin/`.
   `lodestone-library/src/source` reads a source into memory, the user looks at each item, and `lodestone-store` takes all chosen ones in one step (D63).
2. **Kept:** items with versions, a project's own versions of them, and the order of the sources are in SQLite. The database is the truth, not the files.
3. **Into a project:** `files.rs` turns items into the files that Claude Code reads, `look.rs` compares them with the folder, and `apply.rs` writes them, with a
   copy of what was there (D60).
4. **Into a session:** MCP servers, and skills whose tags the task has, go to the session directly and not through the project's folder (`session.rs`, D62).
5. **Out:** `source/export.rs` writes a pack, after `source/scan.rs` has looked for what is private (D64).

## The way of a request

1. **Written** in the one box (`app/ui/src/screens/box`), the same on the first page, in a project and in a talk (D141, D144). Below every other screen stands a slim one (`frame/SlimBox.tsx`).
2. **Found:** `detect.rs` in `lodestone-domain` finds by rules which projects, branches, items and document belong to it (D136).
3. **Understood:** `prompts/understand.md` turns the user's words into steps, and the user corrects them (`understand.rs`).
4. **Steps:** `steps_of` in `lodestone-domain/src/walk.rs` makes the list. `commands/walks.rs` works through it and tells the window after each step (`walk:changed`).
5. **A merge** is prepared, counted, read by Claude Code and tested on no branch, and lands last (`lodestone-git/src/prepared.rs`, D134).
6. **The linked projects** are compared with the merge by rules only (`lodestone-links/src/fits.rs`, D139). What stands behind each link is read in the same way (`calls.rs`, D146) and kept in `link_calls`.
7. **A change or an answer** is an ordinary task, and the request waits for its end. A change after an answer waits for a yes first (D152). **A document** is written last, from what the steps found (D140).
8. **A talk** is a request without steps, and every message that follows another one belongs to its talk (`thread`). `lib/talk.ts` makes one line of points of them, and `screens/talk` shows it with
   what it is about beside it (D144).
9. **Kept** as one JSON row in `walks`, so a request goes on after a restart.

## The code in the user's folder

- `commands/code.rs` reads and writes files of the project, and `lodestone-git/src/code.rs` keeps what was there before and takes one part of a change out (D145).
- `screens/code` in the window has both places: `CodeScreen` with the files, one open file and the commit, and `BranchesScreen` with the list, the picture (`lib/lanes.ts`) and the details.
- `lib/patch.ts` reads a patch into lines and parts, counted as git does. `stores/code.ts` keeps open files, notes, half written edits and what was looked at.
- `components/Panes.tsx` puts up to three parts beside each other, with widths that are kept. Later places use it too.
