import type { BranchRow, Finish } from "@/bindings";
import type { Option } from "@/components/Select";
import type { Status } from "@/components/Status";
import { plural } from "@/lib/format";
import { isOver } from "@/lib/tasks";

/** What can happen when the work on a branch is over, in words. */
export const finishWords: Record<Finish, string> = {
  merge: "Merge it",
  pull_request: "Create a pull request",
  keep: "Keep the branch as it is",
};

/** Branches to choose from, each once. A word says which one is checked out, which the team shares, where tasks are, and which only the remote has. */
export function branchOptions(names: string[], { here, shared = [], tasks = {}, remote = [] }: { here?: string | null; shared?: string[]; tasks?: Record<string, number>; remote?: string[] } = {}): Option[] {
  const note = (name: string) => (name === here ? "you are here" : tasks[name] ? plural(tasks[name], "task") : remote.includes(name) ? "only on the remote" : shared.includes(name) ? "shared" : undefined);
  return [...new Set(names)].map((name) => ({ value: name, label: name, note: note(name) }));
}

/** How a branch is, as a word with its sign. */
export function branchState(row: BranchRow): { status: Status; word: string } {
  if (row.is_merged) return { status: "done", word: "Merged" };
  if (row.pr_state === "open") return { status: "running", word: "Pull request" };
  if (row.pr_state === "closed") return { status: "skipped", word: "Request closed" };
  if (row.tasks.some((t) => !isOver(t))) return { status: "in_progress", word: "In work" };
  if (row.ahead) return { status: "ready", word: "Ready" };
  return { status: "todo", word: row.is_ours ? "Empty" : "Yours" };
}
