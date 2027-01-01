import type { IconName } from "../components/ui/icons";
import { facts, inWords } from "./facts";

interface Feature {
  icon: IconName;
  name: string;
  text: string;
}

/** What else is in the app. Each feature is explained once on the page. */
export const features: readonly Feature[] = [
  {
    icon: "image",
    name: "Files with a request",
    text: "Attach files, paste pictures, or type @ and the name of a file.",
  },
  {
    icon: "check",
    name: "Several things in one request",
    text: "Ask in your own words. You see the steps, and one click works through them.",
  },
  {
    icon: "search",
    name: "It finds what belongs to it",
    text: "Linked projects, branches and skills, each with the reason. A merge is compared with their settings.",
  },
  {
    icon: "shield",
    name: "A merge is tried first",
    text: "It is made in a copy, explained and tested. Your branch gets it last.",
  },
  {
    icon: "file",
    name: "Code",
    text: "Your changes, old and new side by side. Click a line to ask for a change there, and commit what you ticked.",
  },
  {
    icon: "git",
    name: "Branches",
    text: "A picture of how they go together, and what is not pushed. Pull one onto another to merge them.",
  },
  {
    icon: "task",
    name: "All my work",
    text: "Every talk, request and task, and words that you never sent. A bin keeps what you delete for 30 days.",
  },
  {
    icon: "search",
    name: "One search",
    text: "Ctrl K finds the words of your talks, tasks, documents and code.",
  },
  {
    icon: "file",
    name: "Documents",
    text: "Find, write and check the Markdown files of a project, by your own layouts and rules.",
  },
  {
    icon: "kanban",
    name: "Board and reports",
    text: "Tasks as columns, a list, by their order or by time. Reports say what it all used.",
  },
  { icon: "bell", name: "Notifications", text: "Your desktop tells you when a task needs you." },
  { icon: "copy", name: "Packs", text: "Share your library as a folder. It is searched for secrets first." },
  {
    icon: "refresh",
    name: "After a crash or a restart",
    text: "Lodestone knows what was done. The project waits until you go on.",
  },
  {
    icon: "play",
    name: "After your plan's limit",
    text: "Tasks can wait for it to end and go on by themselves, if you allow it.",
  },
  {
    icon: "retry",
    name: "Back a few steps",
    text: "The files are saved after each step that changes them. Go back to any of these.",
  },
  { icon: "shield", name: "Always allow", text: "Name an exact command that a project need not ask about again." },
  {
    icon: "terminal",
    name: "Ready-made task folders",
    text: "Each task gets your setup command, a free port and the local files it needs.",
  },
  {
    icon: "search",
    name: "Research and design review",
    text: "A task can look something up, or have its screens reviewed.",
  },
  {
    icon: "pause",
    name: "No endless loops",
    text: `When the same error comes back ${inWords(facts.sameErrors.value)} times, the session ends and you are asked.`,
  },
  {
    icon: "file",
    name: "What the agent was told",
    text: "Each task shows what was sent to the agent, part by part.",
  },
];
