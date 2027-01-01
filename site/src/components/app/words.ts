/**
 * Every word of a button, a sign or a title that the examples borrow from the app, with the file that it lives in.
 * The pieces take only words of this list. A test looks each one up, so a word that changes in the app fails there until
 * it changes here too.
 */
interface Borrowed {
  text: string;
  /** What stands in the source, when the app puts the text together: a name or a number comes in between. */
  source?: string;
  /** Where in the file it is looked for, when it stands there more than once: behind this code. */
  behind?: string;
  file: string;
}

const ui = "app/ui/src";
const project = `${ui}/screens/project`;

const borrowed = [
  // Live, and what a task asks
  { text: "Side by side", file: `${ui}/screens/live/LiveScreen.tsx` },
  { text: "List", file: `${ui}/screens/live/LiveScreen.tsx` },
  { text: "Your own sessions", file: `${ui}/screens/live/LiveScreen.tsx` },
  { text: "guard", source: '{guarded ? "guard" : "no guard"}', file: `${ui}/screens/live/LiveScreen.tsx` },
  { text: "guard, since 22:29", source: "since {formatClock(", file: `${ui}/screens/live/LiveScreen.tsx` },
  { text: "Asks to run a command", source: "to run a command", file: `${project}/task/Asks.tsx` },
  {
    text: "It would work outside this folder.",
    source: "It would work outside this folder",
    file: "crates/lodestone-guard/src/bash.rs",
  },
  {
    text: "it goes on without this.",
    source: "Without an answer by {formatClock(ask.until).slice(0, 5)}, it goes on without this.",
    file: `${project}/task/Asks.tsx`,
  },
  { text: "Allow once", file: `${project}/task/Asks.tsx` },
  { text: "Deny", file: `${project}/task/Asks.tsx` },
  { text: "Always allow...", source: "Always allow", file: `${project}/task/Asks.tsx` },
  { text: "in progress", file: `${ui}/components/Status.tsx` },
  { text: "verifying", file: `${ui}/components/Status.tsx` },
  { text: "done", behind: "statusWord: Record<Status, string>", file: `${ui}/components/Status.tsx` },
  { text: "needs human", file: `${ui}/components/Status.tsx` },
  { text: "with you", file: `${ui}/components/Status.tsx` },
  { text: "Done, in your folder.", source: "Done, {inFolder}.", file: `${ui}/screens/live/Ended.tsx` },
  { text: "Add a message to this run", file: `${project}/task/Say.tsx` },
  { text: "Give it back", file: `${project}/task/ByHand.tsx` },

  // A request, and what was understood
  { text: "What do you want to build or change?", file: `${project}/RequestBox.tsx` },
  { text: "Attach", file: `${ui}/components/Attachments.tsx` },
  { text: "Something new", file: `${project}/Understood.tsx` },
  { text: "One question first", file: `${project}/Understood.tsx` },
  { text: "Only an answer", file: `${project}/Understood.tsx` },
  { text: "Is something different? Say it here.", file: `${project}/Understood.tsx` },
  { text: "Your answer", file: `${project}/Understood.tsx` },
  { text: "Correct it", file: `${project}/Understood.tsx` },
  { text: "Answer", file: `${project}/Understood.tsx` },
  { text: "Do it", file: `${project}/Ways.tsx` },
  { text: "Other ways", source: 'label="Other ways"', file: `${project}/Ways.tsx` },
  { text: "Get the answer", file: `${project}/Ways.tsx` },
  { text: "Do it now, with checks", file: `${project}/Ways.tsx` },
  { text: "The same, and your checks run after it.", file: `${project}/Ways.tsx` },
  { text: "Fits by its size.", source: "`Fits by its size. ${main.note}`", file: `${project}/Ways.tsx` },
  { text: "Lodestone first says how big it is. You approve the tasks.", file: `${ui}/lib/ways.ts` },
  { text: "Plan it", file: `${ui}/lib/ways.ts` },
  { text: "As one task", file: `${ui}/lib/ways.ts` },
  { text: "One task with your checks and a review.", file: `${ui}/lib/ways.ts` },
  { text: "Do it now", file: `${ui}/lib/ways.ts` },
  { text: "One session at once. No plan and no review.", file: `${ui}/lib/ways.ts` },

  // A talk
  { text: "What changes", file: `${ui}/lib/walks.ts` },
  { text: "Does it fit the linked projects", file: `${ui}/lib/walks.ts` },
  { text: "Test it", file: `${ui}/lib/walks.ts` },
  { text: "Look at this first", file: `${ui}/lib/walks.ts` },
  {
    text: "In a safe copy. feat/login does not change.",
    source: 'In a safe copy. ${walk.merge?.into ?? "Your branch"} does not change.',
    file: `${ui}/lib/talk.ts`,
  },
  { text: "Do not merge", behind: "const isOpen = /not committed/", file: `${ui}/screens/talk/Messages.tsx` },
  {
    text: "Merge into feat/login",
    source: '`Merge into ${walk.merge?.into ?? "the branch"}`',
    file: `${ui}/screens/talk/Messages.tsx`,
  },

  // Questions, and the plan
  { text: "Or your own answer", file: `${project}/plan/QuestionsStep.tsx` },
  {
    text: "3 of 3 answered",
    source: "{answered} of {questions.length} answered",
    file: `${project}/plan/QuestionsStep.tsx`,
  },
  { text: "The tasks", file: `${project}/plan/DocumentsStep.tsx` },
  { text: "Before you approve", file: `${project}/plan/DocumentsStep.tsx` },
  { text: "Tasks", file: `${project}/plan/DocumentsStep.tsx` },
  { text: "Estimate", file: `${project}/plan/DocumentsStep.tsx` },
  { text: "Approve and start", file: `${project}/plan/DocumentsStep.tsx` },
  { text: "Left today", file: `${project}/plan/PlanBudget.tsx` },

  // Checks, and one change in several projects
  { text: "Build", file: `${project}/task/Verifier.tsx` },
  { text: "Tests", file: `${project}/task/Verifier.tsx` },
  { text: "Lint", file: `${project}/task/Verifier.tsx` },
  { text: "Acceptance review: failed", source: "Acceptance review", file: `${project}/task/Verifier.tsx` },
  { text: "Verified per project", file: `${ui}/screens/changes/Together.tsx` },
  { text: "Verified together: the contract tests passed", file: `${ui}/screens/changes/Together.tsx` },
  { text: "Approve all", file: `${ui}/screens/changes/ReviewView.tsx` },
  { text: "Approve", file: `${ui}/screens/changes/ReviewView.tsx` },
  { text: "Approved", file: `${ui}/screens/changes/ReviewView.tsx` },
  { text: "approved", source: 'word: "approved"', file: `${ui}/screens/changes/ReviewView.tsx` },
  { text: "waiting for you", file: `${ui}/screens/changes/ReviewView.tsx` },
  { text: "Roll back", file: `${ui}/screens/changes/ReviewView.tsx` },
  {
    text: "Message from billing-api to web-app",
    source: "`Message from ${",
    file: `${ui}/screens/inbox/MessageView.tsx`,
  },
  { text: "told to WEB-41", source: "`Told to ${", file: `${ui}/screens/inbox/messageWords.ts` },

  // git
  { text: "goes into", file: `${project}/git/GitBar.tsx` },
  { text: "3 files not committed", source: "not committed`", file: `${project}/git/GitBar.tsx` },
  { text: "1 commit not pushed", source: "not pushed`", file: `${project}/git/GitBar.tsx` },
  { text: "everything committed", file: `${project}/git/GitBar.tsx` },
  { text: "everything pushed", file: `${project}/git/GitBar.tsx` },
  { text: "Merge into develop", source: "`Merge into ${into}`", file: `${project}/git/GitBar.tsx` },
  { text: "Merge it now", file: `${project}/git/GitBar.tsx` },
  { text: "Push develop", source: "`Push ${name}`", file: `${project}/git/GitBar.tsx` },
  { text: "Push develop now", source: "`Push ${name} now`", file: `${project}/git/GitBar.tsx` },
  { text: "Message", file: `${ui}/screens/code/Commit.tsx` },
  { text: "Commit 3 files", source: '`Commit ${plural(paths.length, "file")}`', file: `${ui}/screens/code/Commit.tsx` },
  { text: "Everything is committed. Changes in your folder show here.", file: `${ui}/screens/code/CodeScreen.tsx` },
  { text: "Undo the commit", file: `${ui}/screens/code/Commit.tsx` },
  { text: "Undo the merge", file: `${ui}/screens/code/Commit.tsx` },
  { text: "Done, in your folder", source: "Done, {inFolder}", file: `${project}/plan/TaskRow.tsx` },
  { text: "Not in your folder", source: "not in your folder", file: `${project}/task/TaskDrawer.tsx` },
  { text: "Take it out again", file: `${project}/task/Decide.tsx` },
  { text: "Put it back in my folder", file: `${project}/task/Decide.tsx` },

  // A merge that does not fit
  { text: "Not decided", file: `${project}/git/MergeToDecide.tsx` },
  { text: "Decided", file: `${project}/git/MergeToDecide.tsx` },
  { text: "Finish the merge", file: `${project}/git/MergeToDecide.tsx` },
  { text: "Try it with my checks", file: `${project}/git/MergeToDecide.tsx` },
  { text: "Take what Claude Code suggests", file: `${project}/git/MergeToDecide.tsx` },
  { text: "Take what feat/currency has", source: "`Take what ${name} has`", file: `${project}/git/MergeToDecide.tsx` },
  { text: "Take what develop has", source: "`Take what ${name} has`", file: `${project}/git/MergeToDecide.tsx` },
  { text: "Merged", file: `${ui}/lib/branches.ts` },

  // What Lodestone finds out about a project
  { text: "Is this project ready for tasks?", file: `${project}/ReadyCheck.tsx` },
  { text: "In the way", file: `${project}/ReadyCheck.tsx` },
  { text: "Look at this", file: `${project}/ReadyCheck.tsx` },
  { text: "Copy it to each task", file: `${project}/ReadyCheck.tsx` },
  {
    text: "How this project works with git",
    source: '<Section title="How this project works with git">',
    file: `${project}/settings/HowItWorks.tsx`,
  },
  { text: "Start from", file: `${project}/settings/HowItWorks.tsx` },
  { text: "When the work is finished", file: `${project}/settings/HowItWorks.tsx` },
  { text: "Names of new branches", file: `${project}/settings/HowItWorks.tsx` },

  // Links, the Inbox and the library
  { text: "calls its API", file: `${ui}/screens/links/words.ts` },
  { text: "is a library it uses", file: `${ui}/screens/links/words.ts` },
  { text: "gets events from it", file: `${ui}/screens/links/words.ts` },
  { text: "shares config with it", file: `${ui}/screens/links/words.ts` },
  { text: "fits", source: 'word: "fits"', file: `${ui}/screens/links/words.ts` },
  { text: "does not fit", source: 'word: "does not fit"', file: `${ui}/screens/links/words.ts` },
  { text: "Goes to", file: `${ui}/screens/inbox/ProposalView.tsx` },
  { text: "It says", file: `${ui}/screens/inbox/ProposalView.tsx` },
  { text: "Accept", file: `${ui}/screens/inbox/ProposalView.tsx` },
  { text: "Edit", file: `${ui}/screens/inbox/ProposalView.tsx` },
  { text: "Reject", file: `${ui}/screens/inbox/ProposalView.tsx` },
  { text: "accepted", source: '{ status: "done", word: "accepted" }', file: `${ui}/screens/inbox/words.ts` },
  { text: "rejected", source: 'word: "rejected"', file: `${ui}/screens/inbox/words.ts` },
  {
    text: "Apply to 2 projects",
    source: '`Apply to ${plural(chosen.length, "project")}`',
    file: `${ui}/screens/library/Apply.tsx`,
  },
  { text: "in sync", source: 'word: "in sync"', file: `${ui}/screens/library/states.ts` },

  // The frame of the window, the overview and the palette
  { text: "New", source: 'label: "New"', file: `${ui}/frame/sections.ts` },
  { text: "Talks", source: 'title="Talks"', file: `${ui}/frame/Sidebar.tsx` },
  { text: "All my work", source: 'label: "All my work"', file: `${ui}/frame/sections.ts` },
  { text: "Project", source: 'label: "Project"', file: `${ui}/frame/sections.ts` },
  { text: "Code", source: 'label: "Code"', file: `${ui}/frame/sections.ts` },
  { text: "Branches", source: 'label: "Branches"', file: `${ui}/frame/sections.ts` },
  { text: "Board", source: 'label: "Board"', file: `${ui}/frame/sections.ts` },
  { text: "Documents", source: 'label: "Documents"', file: `${ui}/frame/sections.ts` },
  { text: "2 not committed", source: "{`${now?.changed} not committed`}", file: `${ui}/frame/StatusLine.tsx` },
  { text: "Ask, or say what to change here", file: `${ui}/frame/SlimBox.tsx` },
  { text: "Send", behind: 'name="send"', file: `${ui}/frame/SlimBox.tsx` },
  { text: "Overview", file: `${ui}/frame/sections.ts` },
  { text: "Projects", file: `${ui}/frame/sections.ts` },
  { text: "Live", file: `${ui}/frame/sections.ts` },
  { text: "All boards", file: `${ui}/frame/sections.ts` },
  { text: "Inbox", file: `${ui}/frame/sections.ts` },
  { text: "Library", file: `${ui}/frame/sections.ts` },
  { text: "Links", file: `${ui}/frame/sections.ts` },
  { text: "Budget", file: `${ui}/frame/sections.ts` },
  { text: "Reports", file: `${ui}/frame/sections.ts` },
  { text: "Find anything", behind: '<Icon name="search" />', file: `${ui}/frame/SearchButton.tsx` },
  {
    text: "1 needs you",
    source: '{`${count} ${count === 1 ? "needs" : "need"} you`}',
    file: `${ui}/frame/StatusLine.tsx`,
  },
  { text: "3 running", source: "{`${count} running`}", file: `${ui}/frame/StatusLine.tsx` },
  { text: "Pause all", file: `${ui}/frame/StatusLine.tsx` },
  { text: "Running now", file: `${ui}/screens/OverviewScreen.tsx` },
  { text: "Needs you", file: `${ui}/screens/live/WorkRows.tsx` },
  { text: "Finished lately", file: `${ui}/screens/live/WorkRows.tsx` },
  { text: "Open", behind: "<Decide task={task}", file: `${ui}/screens/needs/NeedsBand.tsx` },
  { text: "Find a talk, task, document, file or page, or run an action", file: `${ui}/frame/Palette.tsx` },
  { text: "New workspace task", file: `${ui}/frame/Palette.tsx` },
  { text: "Write the library as files into projects", file: `${ui}/frame/Palette.tsx` },
  { text: "Use the light theme", source: "`Use the ${next} theme`", file: `${ui}/frame/Palette.tsx` },

  { text: "Normal", source: '{ value: "1", label: "Normal" }', file: `${ui}/screens/AppSettingsScreen.tsx` },
  { text: "Large", source: '{ value: "1.15", label: "Large" }', file: `${ui}/screens/AppSettingsScreen.tsx` },

  // Budget
  { text: "Limits", file: `${ui}/screens/budget/BudgetScreen.tsx` },
  { text: "The strictest one wins", file: `${ui}/screens/budget/BudgetScreen.tsx` },
  { text: "Today, everywhere", source: "`Today${everywhere}`", file: `${ui}/screens/budget/BudgetScreen.tsx` },
  { text: "Workspace, monthly", file: `${ui}/screens/budget/BudgetScreen.tsx` },
  { text: "billing-api, monthly", source: "`${name}, monthly`", file: `${ui}/screens/budget/BudgetScreen.tsx` },

  // The first start
  { text: "Check your tools", file: `${ui}/screens/SetupScreen.tsx` },
  { text: "Claude Code, found", source: ", found at ${claude.path", file: `${ui}/screens/SetupScreen.tsx` },
  { text: "Signed in to Claude", file: `${ui}/screens/SetupScreen.tsx` },
  { text: "git", source: '`git ${report.git.version ?? ""}`', file: `${ui}/screens/SetupScreen.tsx` },
  { text: "Add project", file: `${ui}/screens/projects/AddProjectDialog.tsx` },
  { text: "Folder", file: `${ui}/screens/projects/AddProjectDialog.tsx` },
  { text: "Stack (optional)", file: `${ui}/screens/projects/AddProjectDialog.tsx` },
] as const satisfies readonly Borrowed[];

export type AppWord = (typeof borrowed)[number]["text"];
export const borrowedWords: readonly Borrowed[] = borrowed;

/** Words of the site itself, on buttons and signs that the app does not have. */
export type SiteWord = "Start the example again" | "works now" | "planned";

/** What may stand on a button or beside a sign. */
export type SignWord = AppWord | SiteWord;
