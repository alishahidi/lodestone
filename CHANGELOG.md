# Changelog

What changed for people who use Lodestone. The versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

- A request is now a talk: one line from your words to the result. It leaves your branch for a safe copy, and comes back when you say so. What it is about stands beside it: the branches, the change, the plan, a conflict or the document.
- You can go on writing in a talk, and "this" means what came before. "Another way from here" tries something else and leaves the first way as it is. While it works you can stop it, say something now, or write what comes next.
- The first page says what waits for you, with the buttons to answer. "Later" puts something aside. Below it is the box.
- There is a box on every page. Your words begin a talk that knows which page you looked at.
- The sidebar shows your last talks, the places of the project that you chose, and those of the workspace. The line below every screen says your branch, what is not committed, what runs and what needs you.
- A clear small change begins at once, with "Stop" and "Take it out again". A merge always shows first which branch goes into which one.
- After a failed test you can test again, and when Claude Code cannot look now, you can go on without the look. The merge then waits for you.
- Files that are not committed are named before a merge starts, and not after its tests.
- The bell and a desktop message tell you when a talk waits for you.
- What you typed and did not send or save is there again after you close the app, also a commit message, a document, a rule or a note of a link.
- What you typed in the Inbox or the box of the Library is never written to the disk, because it can hold a secret. Lodestone now warns you before the window closes while something is still in there.
- A document with a very long name gets a name that the disk takes, also when a letter of it counts twice.
- Code is new: your changes as folders or a list, old and new side by side, every file of the project, and a search. Tick files and whole folders for the commit. "Looked at, next" leads you through, and F7 goes to the next change.
- A new file that may hold secrets, such as `.env` or `server.key`, is not ticked for the commit, and the reason stands beside it. When you tick it, Lodestone says what that means before you commit.
- Click the number of a line to ask for a change there, or to keep a note. You see the new lines before anything is written. All notes go to Claude Code together.
- "Let Claude Code review it" puts its notes at the lines. "Fix it" or "It is fine" ends each one.
- Take one part of a change out, or change a file by hand. Both can be undone, and nothing is written when the file changed on the disk meanwhile. A button opens the file in your editor.
- Branches is new: a picture of how they go together, what is not pushed, and what is new on the remote. Pull one branch onto another to merge them. You can push a branch, undo its merge or rename it without switching to it.
- Branches that only the remote has can be chosen everywhere, also in the box.
- Without a network a merge can go on with what is on this computer. When the branch that gets the merge is behind the remote, it is brought up to date by itself, and you do not have to switch to it.
- The page Code does not finish a merge that a request waits for: it leads you back, so that the look and the tests are not left out.
- When everything is merged already, your question is still answered: what came with that merge is looked at and tested.
- "I did it" after "push" is checked in git.
- Links show what stands behind them: every use with its file and line, and whether it fits. What does not fit is red on the map, and "Fix it" begins a talk in the right project. What is not certain says "not sure".
- Before a commit you see what it breaks in a linked project. You can commit all the same.
- "What would break?" asks Claude Code about a link before you change it. "Every use" lists the uses of all projects.
- A setting that has a default, or that a tool gives by itself, is not called missing any more. An empty one is.
- The Inbox shows what waits and what is open beside each other. A message of another project has a button that lets your project act on it now.
- The Library has clearer names: "What Claude reads" for a file, "Who wins" when two rules disagree, "Who gets what", and "Files in projects". The box below changes the library in your own words.
- "All my work" has every talk, request and task, and what you typed and did not send. A talk can go into a bin, and stays there for 30 days.
- "Find anything" also finds the words of your talks, documents, files of the code, and what was not sent.
- The Board shows its tasks as columns, a list, by their order or by time, for one project or for all. A task opens beside it, and you can go on with the board.
- Documents, Live, Projects, Budget, Reports and Settings are full pages with their list at the left where they have one. The settings of the app and of the project are one page.
- A project page says in one line what needs you, and opens it when you ask. Its code, branches, board and documents are in the sidebar.
- When Lodestone is not sure what your words mean, it offers its guess beside "Continue" and does not take it by itself.
- "Home" is called "Overview" now, and "Requests" is "All my work".
- The branch that you choose in the box is the one that "this branch" means. Before, a merge used the branch that was checked out, and Claude Code asked which one you mean.
- When a request wants the same merge in a linked project, such as the one with the settings, you choose its branch on the card, and one Start begins both. Each is tested and lands on its own.
- The card does not say any more that another project is changed when it is not.
- The card says in one line which branch goes into which one, such as "develop → feat/login", and it changes when you choose or check out another branch. If the branch changed before you press Start, nothing begins.
- A new branch that you choose in the box is made for the merge. Before, the merge went into the branch that was checked out.
- A merge waits for your click whenever something was found: a missing setting, a database migration, or no test. In a second project it always waits.
- "Fix it, then test it" tests the files in your folder, and not your last commit. Two requests can test at the same time.
- "Built, but not tested" is said when only the build ran.
- When you change the whole prompt, Claude Code reads it again before anything starts.
- The branch you chose, a changed prompt and what was understood are still there after a restart.
- A new page begins at its top.
- What Claude Code found is told to the next message of a talk, also when its step needs you or was left out. Your first message stays too in a long talk.
- Something large is shown before it starts, also in Persian: "This is large. Plan it first?". You can still do it at once.
- A project that you only name is added, and yours stays. Words that begin with "In web-app, ..." go there, and "Back" takes your project again.
- Below the words, a linked project says "read too" only for a merge. For anything else Claude Code gets its name, and it says "named".
- A press right after the last letter is not lost any more.
- When Lodestone asks something, "Answer" is the main button. "Say something and try again" shows what Claude Code said above the field.
- "Leave it out" in a talk skips the task too. Before, finished work that waited for its branch still came into your folder later.
- A talk says when you took its change out again, and that the tasks of an approved plan run.
- Start and the buttons of a dialog stay in sight in a small window. When the work ends while you write, you go on writing.
- A file with a Persian name, or with any letter outside of English, shows its change on the page Code.
- When you ask something and want a change after it, the answer comes first, and the change waits for "Make the change". You can also leave it out.
- "Run the tests, and if they fail fix them" changes nothing by itself when the tests passed. It tells you that they passed, and asks.
- A merge waits for your click when a linked project could not be read, or when you did not say yet that you trust it.
- "Also reads" stands only where another project is really read. Everywhere else it says "Named, but not read".
- When a change cannot begin, the branch that you chose stays chosen. Before, "Try again" worked on the branch that was checked out.

## [0.1.0-alpha.7] - 2026-12-26

- One box for everything, the same on Home and in a project. Write what you want in your own words: do, plan, fix, ask, "what is running?", "stop BIL-12", or a rule for later. All screens and buttons are still there.
- Choose how it works: Ask first, Just do it, Only answer, or Just talk. A talk changes nothing, is kept, and any answer can become a request.
- Lodestone makes a good prompt of your words: when it is done, and what it assumed. You can read, change and copy the whole prompt before the start.
- A merge is compared with your linked projects: which new settings and routes are missing there, with the file and the line. It works for many languages and tools, and never reads out a value. "Add it" makes a task in the other project.
- "And create a document" writes one as the last step, from what the other steps found. The page has a button to open it.
- Requests, a new screen: every request and talk of all projects, and words that you never sent, with a search. Open requests are also in the sidebar.
- `+` adds another project, a skill or a document, and `/` lists commands and your library.
- Links finds the project that says how another one runs, such as a folder `k8s/billing-api`. It only offers it.
- Lodestone finds by itself which other projects belong to a request, such as the one with its settings, and which skill or document you mean. The steps say what else is read, and why. It looks
  for links between your projects in the background, only in the files on this computer.
- A task is not called "open in a terminal" any more when another program only started at the same moment.
- A merge that you ask for together with a change, such as "and write a document", is looked at for what can go wrong again. Before, it only got the tests.

## [0.1.0-alpha.6] - 2026-12-26

- Spinners and grey loading shapes never stand still any more, also when your desktop asks for less motion. Settings > Motion lets you choose: System, Full or Less.
- While Claude Code reads a request, plans, or reads the Inbox, you see what it says and does. The whole log can be opened, also afterwards and when it failed.
- Reading a request can be stopped.
- Ask for several things at once, such as "merge staging into this branch, tell me what changed and if it is safe, and test it". You see the steps, press Start once, and Lodestone works through them. Commits, pushes and pull requests still wait for your click.
- A merge that you ask for this way is made in a copy first. You see which files it changes, what to look at, and whether your tests pass, and your branch gets it last. When something is wrong, you decide.
- Each request has a page with its steps, its result and its logs, where you can ask questions about it. Requests is a tab of the project, and what waits for you is also on Home, on Live and in the sidebar.
- Home has a box to begin a request in any project.
- Documents, a new tab: every Markdown file of the project in one place, to find, read and edit with a preview. Make one or many by a layout, empty or written by Claude Code by your own rules. It shows links that lead nowhere and places that are not filled in. Save a copy as Markdown or web page, or print it as PDF.
- When something takes long to load, Lodestone says in words what it waits for.

## [0.1.0-alpha.5] - 2026-12-26

- Links finds more: a library that a project uses only on a shared branch such as `develop`, the files of a Spring Cloud Config server, services that are called by their name, and Maven names from properties.
- Each link that is found says the file and the line, and whether it is sure or only likely. Many packages of one library are one suggestion.
- The right mouse button opens a menu of Lodestone and not the one of a browser: cut, copy, paste and select all for texts, and the actions of a project, a task, a link or a library item. The Menu key and Shift+F10 open it too.
- Library: tell Lodestone in your own words what to change, such as "make this rule shorter". It shows you the change, and saves it only after your yes.
- Library > Apply says that you normally do not need it, what it writes and where, and how to undo it. No project is ticked at the start.
- When a folder above a project has rules for Claude Code, Lodestone offers to take them into your library. Library > Packs lists these folders.

## [0.1.0-alpha.4] - 2026-12-26

- Lodestone can tell you when a newer version is out: a line in the sidebar, with what is new and the command to update. It asks you first whether it may look. Then it asks GitHub once a day, sends nothing about you, and never installs anything by itself.
- Settings has a switch for this, and "Check now".

## [0.1.0-alpha.3] - 2026-12-25

- The search (Ctrl K) always takes what you type, also when you open it right after you closed a task.
- A newer SQLite, with a corrected security problem. Your data stays as it is.

## [0.1.0-alpha.2] - 2026-12-25

A small correction. It is still an alpha: commit your work or back it up before you try it. What Lodestone does and needs is in the notes of [0.1.0-alpha.1](https://github.com/alishahidi/lodestone/releases/tag/v0.1.0-alpha.1).

- The AppImage no longer puts its own folders into the `PATH` of Claude Code. The `.deb` and `.rpm` never did.

## [0.1.0-alpha.1] - 2026-12-25

The first public version. **It is an alpha: things can break, and can change from one version to the next.** Commit your work or back it up before you try it.

### What it does

- Plans a request in plain words: one task, a few tasks, or documents and a roadmap for something large. Nothing starts before you agree.
- Runs tasks with your own Claude Code, each in its own git worktree, up to three at a time. It checks the result with the commands of your project and a review, and brings it into your folder, not committed.
- Shows every run live. You can write to it, pause it, answer its questions, and go back to a checkpoint.
- Asks or refuses when a session wants to do something risky, such as a push or a change outside its project.
- Commits, pushes, merges and opens pull requests when you click, and never by itself.
- Plans and checks one change in several projects.
- Keeps one library of rules, agents, skills, hooks and commands, and gives it to each session.
- Counts tokens and cost, and stops at the limits that you set.

### Needs

- Linux on x86_64, with glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36, or later.
- git, and [Claude Code](https://docs.anthropic.com/en/docs/claude-code), signed in. Lodestone uses your own plan or key.

### Known limits

See the [list](https://github.com/alishahidi/lodestone/blob/main/docs/product/known-limits.md). The most important ones: Windows, macOS and other AIs do not work yet, and the guard is no wall against a program of your own project.

[0.1.0-alpha.7]: https://github.com/alishahidi/lodestone/releases/tag/v0.1.0-alpha.7
[0.1.0-alpha.6]: https://github.com/alishahidi/lodestone/releases/tag/v0.1.0-alpha.6
[0.1.0-alpha.5]: https://github.com/alishahidi/lodestone/releases/tag/v0.1.0-alpha.5
[0.1.0-alpha.4]: https://github.com/alishahidi/lodestone/releases/tag/v0.1.0-alpha.4
[0.1.0-alpha.3]: https://github.com/alishahidi/lodestone/releases/tag/v0.1.0-alpha.3
[0.1.0-alpha.2]: https://github.com/alishahidi/lodestone/releases/tag/v0.1.0-alpha.2
[0.1.0-alpha.1]: https://github.com/alishahidi/lodestone/releases/tag/v0.1.0-alpha.1 
