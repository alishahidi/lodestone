import type { ChangeEntry, ChangePart, ChangeSet, Project, ProjectSummary, WorkVerdict } from "@/bindings";
import type { Status } from "@/components/Status";
import { isOver } from "@/lib/tasks";

/** The parts that change something, in the order they run. */
export const changing = (change: ChangeSet): ChangePart[] => change.parts.filter((p) => p.plan);

/** "billing-api", also for a project that is gone. */
export const nameIn = (projects: ProjectSummary[], id: string): string =>
  projects.find(({ project }) => project.id === id)?.project.name ?? "a deleted project";

/** The projects of these parts, in the same order. Without those that are gone. */
export const projectsOf = (parts: ChangePart[], projects: ProjectSummary[]): Project[] =>
  parts.flatMap((part) => projects.find(({ project }) => project.id === part.project_id)?.project ?? []);

/** How many parts come one after the other before this one. */
function depth(part: ChangePart, parts: ChangePart[]): number {
  const before = parts.filter((p) => part.waits_for.includes(p.project_id));
  // The backend gives an order without circles, and every part stands after those that it waits for.
  const earlier = before.filter((p) => parts.indexOf(p) < parts.indexOf(part));
  return earlier.length === 0 ? 0 : 1 + Math.max(...earlier.map((p) => depth(p, parts)));
}

/** "After shared-lib, beside billing-api". */
export function placeOf(part: ChangePart, parts: ChangePart[], name: (projectId: string) => string): string {
  if (parts.length < 2) return "";
  const own = depth(part, parts);
  const beside = parts.filter((p) => p !== part && depth(p, parts) === own).map((p) => name(p.project_id));
  const first = own === 0 ? "Runs first" : `After ${part.waits_for.map(name).join(", ")}`;
  return [first, beside.length > 0 && `beside ${beside.join(", ")}`].filter(Boolean).join(", ");
}

/** "Waits for LIB-11 in shared-lib." Nothing when all that a part needs is over. */
export function waitsFor(part: ChangePart, change: ChangeSet, name: (projectId: string) => string): string | null {
  const open = change.parts.filter((p) => part.waits_for.includes(p.project_id) && p.task && !isOver(p.task));
  // Of projects that need each other, the first in the order goes first.
  const earlier = open.filter((p) => change.parts.indexOf(p) < change.parts.indexOf(part));
  if (earlier.length === 0) return null;
  return `Waits for ${earlier.map((p) => `${p.task?.key} in ${name(p.project_id)}`).join(" and ")}.`;
}

/** What a change set is called: its title, or the first line of the request until it has one. */
export const titleOf = ({ title, request }: ChangeSet): string => title || (request.split("\n")[0] ?? "");

/** Whether nothing is left to do: each of its tasks is done, skipped or deleted. */
export const isFinished = (change: ChangeSet): boolean =>
  change.state === "approved" && changing(change).every(({ task }) => !task || isOver(task));

/** Whether the user has decided about all the work too. */
export const isReviewed = (change: ChangeSet): boolean => isFinished(change) && !change.parts.some((p) => p.verdict === "waiting");

/** How a finished change set ended for the user. Nothing when there was no work to decide about. */
function decided({ parts }: ChangeSet): { status: Status; word: string } | null {
  const having = (verdict: WorkVerdict) => parts.filter((p) => p.verdict === verdict).length;
  if (having("waiting") > 0) return { status: "needs_human", word: "waiting for your review" };
  const [approved, back] = [having("approved"), having("rolled_back")];
  if (approved === 0) return back === 0 ? null : { status: "skipped", word: "rolled back" };
  return { status: "done", word: back === 0 ? "approved" : `${approved} of ${approved + back} approved` };
}

/** How far a change set is, as a sign and in words. */
export function stateOf({ change, planning }: ChangeEntry): { status: Status; word: string } {
  if (planning) return { status: "planning", word: "planning" };
  if (change.state === "described") {
    return change.problem ? { status: "failed", word: "could not be planned" } : { status: "draft", word: "not planned" };
  }
  const parts = changing(change);
  if (change.state === "planned") {
    return parts.length === 0 ? { status: "completed", word: "nothing to change" } : { status: "awaiting_approval", word: "awaiting approval" };
  }
  const ended = isFinished(change) ? decided(change) : null;
  if (ended) return ended;
  const done = parts.filter(({ task }) => task?.status === "done").length;
  if (isFinished(change) && done === 0) return { status: "skipped", word: "nothing was done" };
  const works = parts.some(({ task }) => task?.status === "in_progress" || task?.status === "verifying");
  const stuck = parts.some(({ task }) => task && ["needs_human", "failed", "blocked"].includes(task.status));
  const paused = parts.some(({ task }) => task?.status === "paused");
  const isUntouched = parts.every(({ task }) => !task || task.status === "todo" || task.status === "ready");
  if (change.started_at == null && isUntouched && !isFinished(change)) return { status: "todo", word: "not started" };
  const status = isFinished(change) ? "done" : stuck ? "needs_human" : works ? "in_progress" : paused ? "paused" : "todo";
  return { status, word: `${done} of ${parts.length} done` };
}
