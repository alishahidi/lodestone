import type { BranchRow, Finish } from "@/bindings";
import type { Status } from "@/components/Status";
import { isOver } from "@/lib/tasks";

/** What can happen when the work on a branch is over, in words. */
export const finishWords: Record<Finish, string> = {
  merge: "Merge it",
  pull_request: "Create a pull request",
  keep: "Keep the branch as it is",
};

export const finishes = Object.keys(finishWords) as Finish[];

/** How a branch is, as a word with its sign. */
export function branchState(row: BranchRow): { status: Status; word: string } {
  if (row.is_merged) return { status: "done", word: "Merged" };
  if (row.pr_state === "open") return { status: "running", word: "Pull request" };
  if (row.pr_state === "closed") return { status: "skipped", word: "Request closed" };
  if (row.tasks.some((t) => !isOver(t))) return { status: "in_progress", word: "In work" };
  if (row.ahead) return { status: "ready", word: "Ready" };
  return { status: "todo", word: row.is_ours ? "Empty" : "Yours" };
}
