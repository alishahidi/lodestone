# Changelog

What changed for people who use Lodestone. The versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

The app has a new shape: you talk to it, and you see one line from your words to the result. Everything from before is still there, and your data is taken over. Before the update, Lodestone makes a copy of its database.

### A talk, from your words to the result

- **Each request is a talk.** It leaves your branch for a safe copy, and comes back when it is done. Beside it stands what it is about: the branches, the change, the plan, a conflict or the document.
- **Go on writing in it.** "This" means what came before. While it works you can stop it, say something now, or write what comes next. "Another way from here" tries something else and leaves the first way as it is.
- **It remembers what was found.** What Claude Code found out is told to your next message, also when its step needs you or was left out, and your first message stays in a long talk.
- **When you ask something and want a change after it,** the answer comes first, and the change waits for "Make the change". "Run the tests, and if they fail fix them" changes nothing by itself when they passed.
- **A clear small change begins at once,** with "Stop" and "Take it out again". When Lodestone is not sure what you mean, it offers its guess and does not take it by itself.
- **Something large is shown before it starts,** in English and Persian: "This is large. Plan it first?". The size is guessed by your words, and you can still do it at once.
- A project that you only name is added, and yours stays. Words that begin with "In web-app, ..." go there, and "Back" takes your project again.
- When Lodestone asks something, "Answer" is the main button. "Say something and try again" shows what Claude Code said.
- "Leave it out" means it: that work does not come into your folder later either. The talk also says when you took a change out again.
- **The first page says what waits for you,** with the buttons to answer. Every other page has a box too, and it knows which page you look at.
- The bell and a desktop message tell you when a talk waits for you.

### Merges

- **The branch that you choose is the one that gets the merge.** Before, it was the one that is checked out, and a merge could go into the wrong branch. The card says it in one line, such as "develop → feat/login". When the branch changed before you press Start, nothing begins.
- **A merge waits for your click when something was found:** a missing setting, a database migration, or no test. In a second project it always waits.
- It waits too when a linked project could not be read, or when you did not say yet that you trust it. "Read too" stands only where another project is really read.
- **Not yet:** "Fix X and merge it" does not commit X. The fix lies in your folder, and the merge takes only what is committed. Commit the fix before you let the merge go on.
- One request can bring the same merge into a linked project, such as the one with the settings. Each is tested and lands on its own.
- Files that are not committed are named before a merge starts, and not after its tests.
- After a failed test you can test again. When Claude Code cannot look now, you can go on without the look, and the merge waits for you.
- Without a network a merge can go on with what is on this computer. A branch that is behind the remote is brought up to date by itself, and you do not have to switch to it.
- When everything is merged already, your question is still answered: what came with that merge is looked at and tested.
- "Built, but not tested" is said when only the build ran. Two requests can test at the same time.

### Code and Branches, two new pages

- **Code** shows your changes as folders or a list, old and new side by side, and every file of the project, with a search. Tick files and whole folders for the commit. "Looked at, next" leads you through, and F7 goes to the next change.
- **Click the number of a line** to ask for a change there, or to keep a note. You see the new lines before anything is written. "Let Claude Code review it" puts its notes at the lines too.
- **A new file that may hold secrets,** such as `.env` or `server.key`, is not ticked for the commit, and the reason stands beside it.
- Take one part of a change out, or change a file by hand. Both can be undone. A button opens the file in your editor.
- **Branches** is a picture of how they go together, what is not pushed, and what is new on the remote. Pull one branch onto another to merge them. Push, rename, or undo a merge without switching to the branch.
- Branches that only the remote has can be chosen everywhere.

### Links between projects

- **A link shows every use behind it,** with its file and line, and whether it fits. What does not fit is red on the map, and "Fix it" begins a talk in the right project. What is not certain says "not sure".
- **Before a commit you see what it breaks in a linked project.** You can commit all the same.
- "What would break?" asks Claude Code before you change something.
- A setting that has a default, or that a tool gives by itself, is not called missing any more.

### Find everything again

- **What you typed and did not send or save is there again** after you close the app: also a commit message, a document, a rule or a note. Only the Inbox, the box of the Library, and items with fields for keys are not kept, because they can hold a secret. Lodestone warns you before the window closes while something is still in there.
- **"All my work"** has every talk, request and task, and what you never sent. A deleted talk stays in a bin for 30 days.
- **"Find anything" (Ctrl K)** also finds the words of your talks, documents, files of the code, and what was not sent.
- **You stay where you are.** When work that you started ends, it does not take you away from the page that you went to. A merge that needs you then says so, with a button that leads there.

### Every page

- The sidebar shows your last talks, the places of the project that you chose, and those of the workspace. The line below says your branch, what is not committed, what runs and what needs you.
- "Home" is called "Overview" now, and "Requests" is "All my work". Code, Branches, Board and Documents of a project are in the sidebar.
- The Board shows its tasks as columns, a list, by their order or by time, for one project or for all. A task opens beside it.
- The Inbox shows what waits and what is open beside each other. A message of another project has a button that lets your project act on it now.
- The Library has clearer names: "What Claude reads" for a file, "Who wins" when two rules disagree, "Who gets what", and "Files in projects". The box below changes the library in your own words.
- The settings of the app and of the project are one page.

### Corrected

- A document with a very long name gets a name that the disk takes, also when a letter of it counts twice.
- When you change the whole prompt, Claude Code reads it again before anything starts.
- The branch you chose, a changed prompt and what was understood are still there after a restart.
- A card does not say any more that another project is changed when it is not.
- When a change cannot begin, the branch that you chose stays chosen. Before, "Try again" worked on the branch that was checked out.
- A file with a Persian name, or with any letter outside of English, shows its change.
- A press right after the last letter is not lost, and Start and the buttons of a dialog stay in sight in a small window.
- On a day when the clock goes back at midnight, the budget counts the first hour too.
- Library > Packs says when it cannot be read, and does not load for ever.
- In a small window, a long project name does not push its status and the button to copy its path out of the line.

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
