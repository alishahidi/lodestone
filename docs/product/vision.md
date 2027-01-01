# Vision

Lodestone is an open-source desktop app (Tauri; Linux first, Windows and macOS [planned](roadmap.md)) that turns your own Claude Code into a
calm, supervised engineering team. It runs on your computer, with your Claude Code sign-in. Nothing leaves the machine
except what Claude Code itself sends.

## Who it is for

Developers and small teams who already use Claude Code and want it to take on bigger work across one or many
repositories without watching a terminal all day, and without losing control of cost, scope or quality.

## What a user can do

1. **Group projects into workspaces.** A project is a folder on disk with a git repository. A workspace groups
   related projects: they share a budget, a library of instructions, and links to each other.
2. **Ask for work in plain words.** Each request is a talk: one line from the words to the result, where the user can go on writing,
   stop it, or try another way. Lodestone sizes the work:
   - Small: one task that runs now.
   - Medium: 3 to 8 tasks, which the user approves.
   - Large: up to 5 clarifying questions, then `RULES.md`, `PRD.md`, `ARCHITECTURE.md` and a roadmap of
     milestones and tasks, all editable, which the user approves.
3. **Let it work, supervised.**
   - Tasks run one to three at a time, each in its own git worktree.
   - Each task is checked by a verifier (build, test, lint, scope check, acceptance review). Then its work comes into the
     user's own folder, not committed. The user looks at it on the page Code, line by line, and commits and pushes with a click.
   - A merge is made and tested in a safe copy first. It waits for a click when something was found. Branches shows how all
     branches go together.
   - A failed check is retried with the verifier's output. After the last attempt the task goes to "needs human".
4. **Watch and steer live runs.**
   - See every run as it happens: messages, tool calls, file edits, command output, todos, and tokens and cost.
   - Add a message to a running task, pause, cancel, or approve or deny a command.
   - Roll back to any checkpoint, or retry from it.
5. **Change several projects at once.** A workspace task is planned as a change set: one task per project, in
   dependency order. Each project is verified, then all of them together where possible.
   The whole change set is reviewed on one screen, approved together, and can be rolled back per project.
6. **Let projects talk to each other.**
   - Links record how projects depend on each other: a library, an API, events, shared config. Each link has a
     contract note, and shows every use behind it, with its file and line. What does not fit any more is said before a commit.
   - A project's agent can leave a message for another project. It appears in that project's inbox and in its
     next context.
7. **Keep one library of everything that guides the agents**: rules, agent instructions, agents, skills, hooks,
   commands, MCP servers, context documents, templates and request collections. It is kept per workspace, with
   project overrides.
   - Set the order that decides which instruction wins.
   - Every session gets it without a file in the project. Who wants the files there writes them with a preview, a merge and a backup.
   - See drift, and see the merged instructions for any file.
   - Share the library as a pack. A secret scanner checks every pack on export.
8. **Drop in anything** (files, notes, chat exports, screenshots, a folder). Lodestone proposes what each becomes:
   rules, agents, skills, hooks, context, decisions, task drafts or links. It shows conflicts and duplicates. The
   user accepts, edits or rejects each one. "Align everything" cleans up the whole library as one reviewable change.
   Importing an existing setup works the same way.
9. **Stay within budget.**
   - Daily, workspace, project and task budgets. The strictest one wins.
   - At 70 % new runs use a cheaper model, at 90 % runs pause, and at 100 % runs stop.
   - Each plan gets a budget estimate before it is approved.
10. **Find everything again.** "All my work" has every talk, request and task, and words that were never sent. One search finds
    the words of talks, tasks, documents and code.
11. **See what happened.** Reports per project and per workspace: tasks, commits, time, cost and failures.

## Principles

- **Local first and private.** No account, no server, no telemetry. Lodestone itself asks the network for one thing: once a
  day, and only after a yes, whether GitHub has a newer version. Nothing about the user is sent. Secrets never go into the database, logs,
  packs or context.
- **Never destroy the user's work.**
  - Lodestone commits and pushes only after a click, and never force-pushes. A merge that you asked for lands by itself only when
    its tests passed, nothing was found and your team does not share the branch.
  - Work that would write over a changed file waits, and says why.
  - Deleting in Lodestone removes only its own records.
  - Files it writes into a project (`.claude/` and instruction files) are merged and backed up, never blindly
    overwritten.
- **The user stays in charge.** Plans, change sets and library changes are proposals until approved. Full
  autonomy is off by default.
- **Honest.** Usage shown live is marked as an estimate. A failure says what failed and why. A check never passes
  by being loosened.
- **Calm.** The design is for long sessions: soft contrast, one accent, status always as a word.
- **Works for any stack and any team.** Nothing is tied to one language, company or person.

## What is not there yet

See the [known limits](known-limits.md) and the [roadmap](roadmap.md).
