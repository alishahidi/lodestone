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
- Rules in the folders above a project are found and offered. They count in Lodestone only after you took them into the library.
- A merge that was begun in a terminal must be ended there.
- Code knows no language: its colours come from a few rules that most languages share, and are sometimes wrong. It is no editor, and has a button that opens yours.
- A very long change is shown in part. A file that may hold a secret by its name cannot be changed in Lodestone.
- Before a commit, a new file that may hold secrets is known by its name only. Nobody looks for a key inside of `notes.txt`.
- A commit cannot be opened from the picture of the branches yet, and only the newest 300 commits are in it.
- Pull requests need `gh` or `glab`. For other hosts Lodestone pushes, and you open the request on the website.

## Work

- Two tasks at once that both change a lock file can end in a conflict that you must decide.
- After a limit of your Claude plan, tasks can go on by themselves. A plan that was being written waits for you.
- The plan of one project has no "Change this plan" yet, only the plan of a workspace task.
- What you use in your own sessions is not counted in the budget. A run that is stopped counts a little too low.
- Research that opens many pages uses many tokens, and nothing warns before it.
- Projects are checked together only when they have contract tests. For Maven and Go you name the command yourself.

## Requests and documents

- What Claude Code says about the risks of a merge is an opinion. It can miss something, so the page also lists what nobody looked at.
- "Fix X and merge it" does not commit X: the fix lies in your folder, and the merge takes only what is committed. Commit it before you let the merge go on.
- A merge is tested with the commands of the project's settings. Without them the page says that nothing was tested.
- The uses behind a link are found by rules that read files. They know the usual ways to write a route, an event or a package, and say "not sure" about the rest. They are as old as the last look; "Look again" reads the files anew. Only what was there at an earlier look is called gone: what went before the first one is not named. While a file of the other project cannot be read, nothing in it is called gone.
- The comparison with linked projects knows the usual ways to read and set a name in many languages and tools, not all of them. What it does not know, it does not name. A name that a program puts together while it runs is not found.
- A route that is not found in a gateway is shown as unclear, because a gateway can change a path on the way.
- Whether a request is large is a guess by its words, in English and Persian. Something large can begin as a small one, and a small one can be shown with "Plan it" first. "Other ways" beside the button has all ways before anything starts.
- What a message means at once, such as "what is running?", is known in English and Persian. In other languages Claude Code reads it.
- Documents shows Markdown files only, without pictures. A PDF is made in the print dialog, with "Print to File".
- A web page or a PDF is one document. Several documents are not joined into one file.

## Text that is not saved

- What you type in the Inbox, the box of the Library, and items of the library that have fields for keys (hooks, MCP servers and the like) are lost when the app closes: they can hold a secret,
  and Lodestone writes none to the disk. It warns before the window closes, but not before the computer is switched off. Everything else that you typed is there again.
- "All my work" and the search know the newest 200 messages of a workspace. Older ones stay in the page Requests of their project, which also ends at 200.
