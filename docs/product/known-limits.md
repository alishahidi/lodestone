# Known limits

What Lodestone does not do yet, or not well. The [roadmap](roadmap.md) says what comes next.

## In general

- It works with Claude Code on Linux only.
- It is young. Few people have used it, and only on a few kinds of projects.
- Nobody has tried it with a real screen reader yet. Automatic tests check names, keyboard, focus and contrast.

## Safety

- **The guard is no wall.** It refuses or asks about risky commands of a session. A program or a script of your project, such
  as its tests, can still do what any program on your computer can.
- It does not see what a program after `python3 - <<END` starts, or a script that one command downloads and the next one runs.
- A copied `.env` value can be printed by a program that a session runs, and Claude Code then sees it.

## Projects

- A project needs git and at least one commit.
- Projects whose build or tests need git submodules do not work.
- When a project is added, Lodestone does not find the rules in the folders above it. Import that folder once in the Library.
- A merge that was begun in a terminal must be ended there.
- Pull requests need `gh` or `glab`. For other hosts Lodestone pushes, and you open the request on the website.

## Work

- Two tasks at once that both change a lock file can end in a conflict that you must decide.
- After a limit of your Claude plan, tasks can go on by themselves. A plan that was being written waits for you.
- The plan of one project has no "Change this plan" yet, only the plan of a workspace task.
- What you use in your own sessions is not counted in the budget. A run that is stopped counts a little too low.
- Research that opens many pages uses many tokens, and nothing warns before it.
- Projects are checked together only when they have contract tests. For Maven and Go you name the command yourself.

## Text that is not saved

- What you type in the Inbox, and in a library item without "Save", is lost when the app closes.
