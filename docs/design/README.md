# Design

The look and behaviour of every version-1 screen, made in Claude Design from
[the brief](claude-design-prompt.md) in December 2026.

| Path | Holds |
| --- | --- |
| `screens/*.png` | Each screen and state at 1280×820. File names are the prototype's routes |
| `prototype/` | The clickable prototype: React, Tailwind 4 and example data |
| `logo/` | The magnet and the word as SVG, for dark and light, and the opening animation as GIFs |
| `claude-design-prompt.md` | The brief the design was made from |

## The look in short

- Warm graphite (`#1e1d1c`) with soft off-white text (`#cac7bf`), about 10:1. Light theme on warm paper
  (`#efebe3`). One muted steel-blue accent.
- Fantasque Sans Mono everywhere, regular and bold only, with tabular numbers.
- Structure from alignment, hairlines and tables, not cards. Radii 2–6 px.
- Every status has its own glyph shape and word (`.st-*` in `components.css`); colour only reinforces them:

  | Status | Glyph |
  | --- | --- |
  | todo | empty ring |
  | ready | ring with a dot |
  | in progress | half-filled ring |
  | verifying | dashed ring with a tick |
  | done | tick |
  | failed | cross |
  | blocked | square with a bar |
  | needs human | diamond with "!" |
  | skipped | slashed ring |
  | paused | two bars |
- Runs are drawn as a "tape": one tick per tool call.

## The logo

- The magnet with the blue stone is the icon everywhere. Where there is room it opens into the word "lodestone", and
  the magnet becomes its "n".
- In the app: `<Logo extended={open} />` in `src/components/Logo.tsx`. It opens in 760 ms, can turn back half way, and
  switches at once when the user has turned motion off.
- The sidebar uses it: a click on the logo, or on Collapse at the bottom, switches between the full sidebar and a
  48 px strip of icons. The app remembers the choice.
- App icons come from `app/src-tauri/icons/lodestone.svg`: run `pnpm tauri icon app/src-tauri/icons/lodestone.svg`,
  then delete the `android` and `ios` folders it makes.

## Using the prototype

- It is a **reference, not code to copy**. Its screens are class components with example data and `any` types.
  Rebuild each one as typed function components on real data (see [rules](../development/rules.md)).
- `styles/tokens.css`, `styles/components.css` and the small components in `src/components` can be ported almost
  as they are.
- To run it, copy the four Fantasque TTFs from `app/ui/src/assets/fonts/fantasque/` into `prototype/src/assets/fonts/`,
  then `pnpm install && pnpm dev` (port 1420).
- Open a screen with `#/<Name>`, e.g. `#/Live`, `#/InboxReview`, `#/HomeLight`. `src/App.tsx` lists all preset
  views.

## Which phase builds which screen

| Screens | Phase |
| --- | --- |
| Main (Home), Projects, Workspaces, Overview, Setup (check tools), AppSettings, Debug | 4b |
| Plan (questions, docs, started) | 5 |
| ProjectBoard, Drawer, Live (read-only) | 6 |
| Drawer context packet | 7 |
| Budget, ProjectBudget | 8 |
| Questions about commands | 9 |
| Live steering (messages, checkpoints) | 10 |
| Library and its tabs, ProjectLibrary, Setup import | 11 |
| Inbox | 12 |
| Links | 13 |
| ChangeSet, Board (workspace) | 14 |
| Research on the Overview, "Result" in the Drawer, the first part of ProjectSettings | 15 |
| Roadmap, Graph, Reports, ProjectReports, palette, tray, ProjectSettings in full | 16 |

## Differences from the prototype

Record any change from the design here, with its reason.

- **A finished feel (24 December 2026),** asked for by the owner in the trial. Where a line below says something else, this one counts:
  - **Lists to choose from** are ours (`components/Select.tsx`), with a tick, the keys, and a search box for branches with "you are here" and "shared". No `<select>` is left. It opens over dialogs and turns at the edge of the window.
  - **Buttons:** one filled button for each place. A button that only leads somewhere is outlined. Quiet ones have a soft ground, so that they never look like text. What is seldom used is behind "..." (`More` in `components/Menu.tsx`). An off button says why, and a busy one shows a small sign that turns, keeps its width and cannot be pressed twice.
  - **The request box** is one box: "Work on" and "Attach" above the words, one button below them. "Plan it", "As one task" and "Do it now" are behind the arrow beside "Continue".
  - **The line about git** has two rows: where the branch goes, with the target as a list in that place, and how it stands.
  - **What needs you:** one button and "..." in each row.
  - **Loading** (`components/Loading.tsx`): grey shapes in the form of what comes, seen only after 150 ms. Their room is there at once, so nothing jumps.
  - **Motion** (`--quick`, `--calm`, `lib/motion.ts`, `components/Moves.tsx`): lists, menus, dialogs, tabs, rows, cards and a changed status, 120 to 220 ms, and nothing at all when the computer asks for less motion.
  - **In a narrow window** "Needs you" on Home has the whole width, and the header of a project shortens its path and stays one row.
- The fonts are the full Fantasque TTFs, with italics, instead of the prototype's Latin subset.
- Dark `--fg3` and `--skipped` are `#9c9990` instead of `#99968d`, so they pass AA on `--sel` (4.57 instead of 4.40).
- The workspace switcher is a menu of workspaces plus "All workspaces", instead of a link to the Workspaces screen.
- Today's gauge in the top bar reads "no budget" while no daily budget is set, without an empty gauge.
- **Palette and tray (phase 16-5):**
  - The palette shows "Ctrl K", and "⌘K" only on a Mac. Each result says what it is in a word, and the bottom line says how many were found.
  - The tray closes with Esc or a click beside it. New entries are bold and are called "New" for a screen reader; there is no colour alone.
  - In a window under 800 px the sidebar is a strip of icons, "Pause all" shows only its icon under 760 px, and tables scroll sideways.
  - Home shows the 20 last active projects when there are more, with "Show all".
- Claude Code missing shows the offline band on every screen except Setup, not only on Home.
- A dialog stays open while its change is being saved, and gives focus back to the button that opened it. It scrolls
  when the window is too short.
- The app opens on the last workspace even when Claude Code is not ready; the band and the health line say what is
  wrong. Setup opens first only when there is no workspace yet.
- The health line shows Claude Code's major and minor version only, so "ready" fits at 1024 px. Debug and Settings
  show the whole version.

Screens of phase 4b. A part whose feature is not built says so in one line, or is left out until its phase:

- **Home:**
  - The main button is "Add project" until workspace tasks exist (phase 14).
  - The note counts projects, not tasks.
  - Budget shows what was used without a gauge where no limit is set.
- **Projects and Home tables:** the Status column is wider, so "awaiting approval" fits at 1024 px. Folder and Stack
  are narrower.
- **Workspaces:** while projects load, or cannot be read, the row says so instead of "idle". "Tokens" is the total, not this week's. Days and months are on the Budget screen.
- **Project:**
  - No branch in the header (phase 7). "Pause project" is disabled.
  - "Edit project" (name, stack, task prefix) and "Delete project" are in its settings, under "Project". The design has no place for them.
  - Activity names a task by its key. Runs say "Run", and a deleted task says "Task".
- **Setup:** after a folder is chosen, "Import a setup" shows the review of the Library, with a field above it for the library that gets the items. The design
  ends at the choice of the folder. Without an import, the last step leads to Workspaces when there is none yet. Missing git
  gets its own command, which the design does not show.
- **Settings:** only theme, path to claude, data folder and telemetry. The data folder has "Copy" instead of "Open"
  and "Move". An empty path means "find it automatically".
- **Debug:** health covers Claude Code, sign-in and git. The log is the tiny test's own stream, without a level filter.
  The test's text says it can use more than 20k tokens, because Claude Code's own instructions and tools
  count too.

Screens of phase 5:

- **Plan, the request and its size:**
  - Before a request is sized, a button and one line below the text do it; the design starts with a sized request.
    While it is sized, the same row shows what is going on and "Cancel". When the text changes, it offers "Size again".
  - A small request has "Run it now", as designed, and "Draft the task first" for who wants to read it.
  - After an approved plan it is empty again, for the next request, with a way back.
  - When nothing is unclear, "Write the plan" is here, because there is no screen of questions.
- **Every wait for Claude Code** has a second line that the design does not show: how long it takes and what it does now
  ("1 min 20 s, reading invoice.py"). When the connection is lost, the first line says so.
- **PlanQuestions:** the default answer is marked "(default)", so the user knows what an open question gets.
  While the plan is written, its progress and "Cancel" are next to "Back". Once it is written, "Continue to the plan"
  leads to it.
- **PlanDocs:**
  - "Before you approve" shows the tasks, the estimate and what is left of each limit that is set. It has no cost: nothing
    says yet what a token of a plan will cost.
    It also shows the progress of the roadmap, and offers to write it again when a document changed.
  - Edit has "Save" and "Discard". An unsaved text stays while another tab is open, and the preview shows it.
  - A milestone in the roadmap opens to its tasks, with what each does and which files it may change, so the user sees
    what they approve. When the file changes behind another tab, it must be looked at again before it is
    approved.
    It shows ids such as `T1`: keys such as `BIL-49` exist only after approval.
  - A small or medium plan has no documents: its milestones and tasks are shown open, under "The tasks".
  - "Approve only" is ours: it keeps the tasks for later. Both buttons are off while a document has unsaved changes.
- **Plan started:** "Work has started" lists every milestone and task: a running one with its step and time, a finished
  one with its commit, and one that needs a person with the reason and "Try again". "Watch live" and "Open roadmap" come
  with their screens. Ours: the same place says "Your tasks are saved", "Work is paused" with the reason, or "All tasks are
  done"; and "Stop now" while a pause waits for a task.
- **ProjectBoard:**
  - "To do" is grouped by milestone when it holds more than one, and a task changes places only inside its own: one
    milestone is done after the other, so any other order would not be followed.
  - A running card has its step, the time and what Claude Code does now, instead of a bar with "4/6": nobody knows how
    many steps a task has.
  - With the keyboard, Alt and an arrow key move a task. Failed, Blocked and Skipped open into columns with "Hide".
- **Drawer:**
  - It shows the task's description, and why it needs a person, above the criteria.
  - A criterion is met, not met, or not looked at yet: nobody knows before the review.
  - The log says which files were changed, without "+18 -4": Claude Code does not report that. It has no "4 of 6 done".
  - "Retry with feedback" is there only for a task that needs a person. A task that runs must be stopped first.
  - **Context packet:** the parts stand in the order of the packet, so rules and architecture are two rows of one colour.
    Lodestone's instructions are everything around the other parts, so they stand last. "Messages from other projects" is there since phase 13. Ours: what was agreed on with linked projects, what was wrong before, Lodestone's own instructions, so
    that the parts add up to the whole, and a line on what Claude Code adds itself. The packet of an earlier attempt opens
    from History.
  - **Checkpoints** stand in the history, below the attempts. The heading says "in this attempt" only when they are all of one. "Edit", "Revert commit", and "Stage" and "Revert" for one
    file are left out: a task is one commit, whole or not at all.
- **Live:** a checkpoint is named by the files that changed ("invoice.py and 2 more"), because nobody gives a step a title. The tape loses its
  beginning when it is too long, not its newest end. In a pane under 300 px "Pause" shows only its icon.
  Going back has no confirmation: what is there is kept, and a line says that a running session ends at once. In the drawer the same
  choice opens as a dialog. The band about circles shows one task at a time, the one that waits longest first, and its buttons work after
  0.6 seconds, because it pushes the panes down. Checkpoints show seconds, because one file often changes twice in a minute. A message that the session has not read yet stands above the box as
  "Waits for the end of its step"; read, it is a "You" line in the log. While the work is checked nobody reads messages,
  and the box says so. The drawer has the same box below its log. "Pause" says "Pausing" until the step ends. A paused task
  keeps its pane in its place, stands in "In progress" on the board, and among what runs on Home. "Cancel" asks why in a dialog. A question about a command
  (phase 9) also says why it is asked and until when it waits, and shows in the drawer; Home links to it. One shows at a time. A pane says
  which attempt it is and what happens now, instead of "step 4 of 6". Its key opens the drawer.
- **Home:** "Running now" has no tape, so that Home does not read the log of every run. "Needs you" has plans to approve
  and tasks that got stuck.
- **"Pause project"** in the header becomes "Resume project". "Pause all" is for all workspaces, and becomes "Resume all".
- **Trust:** the design has no question about trust. Ours is a dialog before a project's first task.
- **Overview:** "Attach" stays disabled: a request is text only so far. While a request is being planned, the line under
  the box says that a new one replaces it.

Screens of phase 8:

- **Gauges:** the marks and the colour follow the user's own thresholds. Orange begins at the warning, red where runs pause.
  Percentages are rounded down, so 90% means that it is really reached: the design's 58% shows as 57%.
- **Limits:** a button at the end of each row sets or changes the limit in a dialog, which the design does not show. Every
  project has a row, also one without a limit, so that a limit can be set. The daily limit says "everywhere" when there
  are more workspaces, because it is for the whole computer and the chart is for one workspace.
- **Below 1000 px** the limits take the whole width, and below 760 px each gauge has its own line.
- **Largest task** is the unfinished one that is closest to its limit.
- **Cache reads** say how many tokens they count as. The design says that they are not counted, but a tenth of them is
  (the project's setting decides).
- **The chart** has three colours, and each model keeps its own. The days that are not looked at are a little paler, but less
  than in the design (90% instead of 78%), so that they keep a contrast of 3:1 in the light theme. Other models, and projects after the first three, are "other" in grey. It is one stop for
  the Tab key, and the arrow keys go from day to day. The daily limit is not drawn when it is more than four times the
  highest day, because the bars would be flat.
- **Settings** has no "Default daily budget": the daily limit is for the whole computer already, and is on the Budget screen.
- **ProjectBudget:** the band says "the next cheaper model" and not one name, because the models of the runs differ. "Strictest,
  applies" stands under the limit's name, so the gauge fits at 1024 px. It leaves out the limit for one task, which stops
  only that task.
- **PlanDocs:** each limit that the plan comes too close to has its own warning, "Close to" below 100% and "Over" from there.
  What is "left" is counted until runs pause, not until the limit. The plan can still be approved.
  What the project's open tasks still need is a row of its own, and the warnings count it.
- **A task that used 150% of its estimate** says "far over its estimate" on the board, in its drawer, on Live and in the
  most expensive tasks. The drawer shows its tokens. The design has no such mark.

Screens of phase 11:

- **Library:**
  - An item has a "Name" field and a delete button. "Used by" is a choice, every project or some of them, instead of a text.
  - The text under the slider says that a priority counts among rules of one sort: the order of the sources comes first (D58). Instructions have no priority.
  - A hook's list of known failures is edited here, instead of "Replace list". A server has its own fields. A request says `{{token}}`, without the keychain.
  - Skills have a name, a description, tags, a text and files. An item from a source says so, with "Check for updates", which opens the tab "Packs". Nothing
    is installed with one click: every way into the library shows the items first.
  - "not saved" stands in the list at an item with changes, and "Discard" next to "Save".
  - When an item changed since the user began to type, the newest version is shown with what the user's text changes in it, and "Keep mine".
- **Precedence:** each row has buttons for up and down beside the drag, so that it works without a mouse. The example names no real module, and a line
  says that Claude Code is told the order but is not forced to follow it.
- **Apply:**
  - A project is opened by its name and chosen by its box. In sync, it cannot be chosen.
  - Files that somebody changed have a box to replace them. Without it they stay, and the change that would be made is shown.
  - The project's own lines are counted ("2 lines of yours kept") and not marked one by one in the change.
  - Ours: files that must be committed before tasks see them, files that git ignores, and "Undo the last time".
- **Workspace plan, "Work on", and "Move to another branch":** the design has neither. The same field and list are in both: one name, and what it means in each project.
- **Library, Projects:** a tab that the design does not have. A table with a tick for each item and project, because some rules are not for every project (asked for in the trial).
- **LibraryPacks:**
  - A pack is a folder instead of a `.lodepack` file (D64). So "Export" asks for a folder.
  - Kinds without items are left out. "2 documents" is off at first. "Private values" also counts values of `.env` files and the user's own folder.
  - The button that exports, the question before a pack is written over, and "Skills of Lodestone" are ours. "Preview pack" opens the items in place of the tab.
  - The review has no design: a list with boxes by kind, and beside it the text of an item or its difference to the library.
- **Drift:** "Check now" is ours. Changes in a JSON file and in the fields at the top of a file cannot be pulled, and the reason is shown.
- **Effective instructions:** a text is a whole rule or file, not one line of it, so no line number is shown. The conventions of a module are not listed:
  only the model sees them, so nothing can be shown as "overruled".
- **ProjectLibrary:** no "Used by", because it is about one project. An arrow back deletes the project's version of an item.
- **Below 1100 px** the lists are narrower, and below 760 px everything stands in one column. A path that is too long loses its beginning.

Screens of phase 12:

- **Inbox:** what is chosen is listed above the text, and only read at "Read and propose". A line below says what happens to it. What is done is folded together below "Waiting".
  A message between projects says also for which project it is and how far it is, in words ("held", "waits for a task"). It opens as a dialog, which has no design: its words, who was
  told it, "Dismiss", "Tell the next task" and "Send to BIL-32 now". One that its task does not say any more is "taken back", and has only "Close".
- **Reading:** the design counts lines and things that were found. Claude Code gives its whole answer at the end, so ours says what it does and for how long, with "Stop". There is no
  "Skip ahead".
- **InboxReview:**
  - "You wrote" is "It says", with the file below it: somebody else can have written what was dropped.
  - A proposal that starts a program has a band with its command. "Accept all" leaves it open.
  - "Edit" opens the fields of the library, and not one text. A decided proposal has "Decide again". "Delete" throws the whole drop away.
  - The change breaks long lines, so that a rule can be read to its end.
  - A long list scrolls by itself, so that the open proposal stays in view. A proposal with an edit that is not saved says "being edited" in the list.
  - A drop in which nothing was found offers "Read again", and says that what was dropped is kept until it is deleted.
- **"Align everything"** (D71): the library is read like a drop, with the same screens. The title says "3 proposals for your library", the quoted words are "It says now", and an item that goes is
  shown whole, as removed. The item that stays is shown too, also when it does not change. The design has only the button.
- **InboxApply:** the files of one project show below the two lists, before they are written. Each project says how many files change, and how many waited already. The last page
  has "Undo" and the files to commit, as in the Library. A project that is only looked at says "not chosen, so nothing is written here".
- **Overview:** "From the Inbox" lists the task drafts of a project. The design puts them on the board under "To do" (D69).

Screens of phase 13:

- **Links:**
  - The map places the projects by itself (D75), so they stand elsewhere than in the design. A project without a link stands below. A large map scrolls in its own box.
  - A link that was only found is dashed and has a question mark, such as "config?". The design says "(detected)", which is too long between two projects. The band says "Found".
  - A line says the kind of the link, or "3 links". What it is about stands beside the map.
  - The links of a project are buttons, and the chosen one shows its note and its tasks. Ours: "Save note" and "Discard", "Choose" for the tasks, "Change link" and "Delete link".
  - Below 1180 px the details stand below the map.
  - A long list of links scrolls by itself, so that the note stays in view. The project that is open scrolls into view on a large map. In a wide window the map takes the room.
  - "Add link" starts with the project that is open. What was typed for a new link stays after Esc, and "Cancel" throws it away.

Screens of phase 14:

- **ChangeSet:**
  - The step "Review" comes with 14-6. After the approval, "Plan" and "Live" are links.
  - No "Add files" and "Add screenshot": a request is text only.
  - The note beside a project says why it is suggested ("named in the request", "billing-api is an API it calls"). The design says what the project does with the field, which nobody knows
    before the planning.
  - While it is planned: what Claude Code does and for how long, with "Stop". The design has no screen for this.
- **ChangeSetPlan:**
  - A part has a number before the approval and its key after it: the task does not exist before. The branch gets its name then too, so the plan only says that there will be one.
  - The reason why a project changes stands below its task, and the criteria, the scope and the description open below that. "Then: verify together" is missing: whether a project has contract tests is known only when its change is there.
  - Ours: "What the projects agree on", "Stay as they are", "Delete", the warnings about limits, and the page after the approval with the status of each task.
  - "Approve only" stands beside "Approve and start", as for one project. No "Runs at once".
- **ChangeSetLive:**
  - The panes are those of the Live screen, with attempts and a step in place of "step 2 of 4" and the bar: nobody knows how many steps there will be.
  - Ours: what a project waits for, the reason when a task needs a person with a link to decide, the summary and the commit of a finished one, and "Start" or "Go on".
  - The line above says how it goes, in place of the hint to try a message. "Finish and review" is there when all tasks are over.
  - When all tasks are over, a line says whether they were verified, alone and together, as in ChangeSetReview.
- **ChangeSetReview:**
  - "Verified together: the contract tests passed" has no number, because Lodestone does not know the output of every test tool. For the same reason "37 of 37 tests" is the list of checks that passed.
  - The whole diff is there and not one file of it, with the numbers at each file.
  - "Contract mismatch" stands there only when a test failed. Otherwise it is "May not fit together", with what the projects agreed on, also when a project was skipped.
  - "Approved" stays, inactive, where "Approve" was, so that a second click does nothing. "Approve" waits until the change is on the screen.
  - Ours: "Check again", why something cannot be rolled back, and "What comes next" with the command to merge. "Commit 2 projects" and "merged to main" are missing, because Lodestone does not merge.
- **Main:** "Add project" stands beside "New workspace task", which is there from the second project on. "Workspace tasks" lists them above the projects. What is finished is folded together.
- **Board:**
  - "To do" is grouped by project and milestone, and a task changes places only inside its own group: projects do not wait for each other's lists. While words filter the board nothing
    changes places, because nobody would see where a task goes.
  - The cards are those of ProjectBoard, with a step and the time in place of "4/6" and "181 of 214 tests".
  - The words filter by key, title, project, tag and path. The note counts what is left: "3 of 158 tasks". A card opens the drawer over this board.

Screens of phase 15:

- **Overview:** ours: "Research" lists what research found out. The design has no place for it.
- **Drawer:** a research task has "Result" in the place of "Diff", and no branch, commit or checkpoints.
- **Verifier:** the findings of the design review are sentences, each with "To correct" or "Could be better".
- **ProjectSettings:** "Look on the web", "Pages", "Contract tests", "Subagents" and "Project" are ours, and the design review and its pictures have a switch each. Each command has a choice of what is found, an own one,
  or nothing. All eight kinds of work have a model. There is no permission mode and no list of tools (D94). "Runs at once" is called "Tasks at once" and is not in the plan any more.

Screens of phase 16:

- **Roadmap:** a bar is the time in which a milestone was worked on, and never a forecast (D92). So what did not start has the words "Not started" in place of a bar, and "Now" stands for "Today", because work often
  takes hours and not weeks. A milestone shows what is left to do first. Its status stands beside its name.
- **Graph:** drawn by Lodestone and not with React Flow (D75), so it scrolls and does not zoom. Finished tasks are not on the critical path (D93). Only the states that are there stand above it, and "Show 31 finished"
  is ours.
- **Reports, ProjectReports:** no hours saved and no "Worth changing" (D95). All tasks are listed instead of "4 more". "Attempts" is called "Sessions". Both have the arrows to other weeks, and tasks that are not done say so.

Git (D114): the design shows only the name of the branch in the header. The bar below it has the target, what waits and the next step, and the tab "Code" has the changes that are not committed, with "Branches" beside it. The mock is in the owner's private notes. A request says "Works on ... in your folder", and the drawer of a finished task has "Take it out again" in place of the commit.

What a request asks for (D115): the box has "Continue" first, and what Claude Code understood stands below it before anything starts. The tab "Code" has a merge that waits, with both sides beside each other. Settings has "How this project works with git" with the source of each fact. The review of a workspace task leads to the code of each project in place of a command. None of this is in the design.
