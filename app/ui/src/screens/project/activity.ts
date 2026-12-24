import type { Event } from "@/bindings";
import { plural } from "@/lib/format";
import { isStatus, statusWord, type Status } from "@/components/Status";
import { runWordOf } from "./task/runWord";

/** One line of a project's activity: a glyph, what it is about, and what happened. */
export interface ActivityLine {
  status: Status;
  subject: string;
  text: string;
}

type Payload = Record<string, unknown>;

function payloadOf(e: Event): Payload {
  return e.payload && typeof e.payload === "object" && !Array.isArray(e.payload) ? e.payload : {};
}

function text(p: Payload, key: string): string | null {
  const v = p[key];
  return typeof v === "string" && v ? v : null;
}

/** Joins what happened with its reason, when there is one. */
function because(what: string, reason: string | null): string {
  return reason ? `${what}: ${reason}` : what;
}

function statusChange(subject: string, p: Payload): ActivityLine {
  if (!isStatus(p.to)) return { status: "todo", subject, text: "changed status" };
  return { status: p.to, subject, text: because(`now ${statusWord[p.to]}`, text(p, "reason")) };
}

function runEnded(p: Payload): ActivityLine {
  const exit = text(p, "exit_status") ?? "ended";
  if (exit === "success") return { status: "done", subject: "Run", text: "finished" };
  const stopped = exit === "cancelled" || exit === "paused" || exit === "interrupted" || exit === "budget_stopped";
  if (exit === "drifted") return { status: "failed", subject: "Run", text: because("was stopped", text(p, "error")) };
  const what = `ended, ${exit.replaceAll("_", " ")}`;
  return { status: stopped ? "paused" : "failed", subject: "Run", text: because(what, text(p, "error")) };
}

/** Whose budget it is, by its scope. */
const budgetOf: Record<string, string> = {
  daily: "today's budget",
  workspace: "the workspace's budget",
  project: "the project's budget",
  task: "the budget for one task",
};

/** Readable line for an event the store writes. Unknown kinds fall back to their name. */
export function describeActivity(e: Event): ActivityLine {
  const p = payloadOf(e);
  switch (e.kind) {
    case "project.changed": {
      const what: Record<string, string> = { created: "added to Lodestone", trusted: "trusted, its commands may run" };
      return { status: "draft", subject: "Project", text: what[text(p, "action") ?? ""] ?? "details changed" };
    }
    case "project.status_changed":
      return statusChange("Project", p);
    case "task.status_changed":
      return statusChange(e.task_key ?? "Task", p);
    case "run.started": {
      const word = runWordOf(text(p, "kind"));
      return { status: "running", subject: "Run", text: word ? `started, ${word.toLowerCase()}` : "started" };
    }
    case "run.ended":
      return runEnded(p);
    case "document.saved":
      return { status: "done", subject: "Document", text: `${text(p, "path") ?? "a document"} saved` };
    case "library.changed":
      return { status: "done", subject: "Library", text: `${text(p, "name") ?? "an item"} ${text(p, "action") ?? "changed"}` };
    case "library.applied": {
      const files = plural(Number(p.files) || 0, "file");
      return { status: "done", subject: "Library", text: p.action === "undone" ? `undone, ${files} put back` : `applied, ${files} changed` };
    }
    case "plan.approved": {
      const change = text(p, "change_set");
      const what = plural(Number(p.tasks) || 0, "task");
      return { status: "done", subject: "Plan", text: change ? `approved, ${what} for "${change}" in several projects` : `approved, ${what}` };
    }
    case "budget.threshold": {
      const what = `${Number(p.percent) || 0}% of ${budgetOf[text(p, "scope") ?? ""] ?? "a budget"} is used`;
      return { status: "blocked", subject: "Budget", text: `${what}, so a run uses ${text(p, "to")} instead of ${text(p, "from")}` };
    }
    case "decision.logged":
      return { status: "done", subject: "Decision", text: text(p, "title") ?? "recorded" };
    case "permission.answered": {
      const said = { allowed: "you allowed", denied: "you denied", expired: "nobody answered, so it did not run" }[text(p, "answer") ?? ""];
      const status = p.answer === "allowed" ? "done" : "blocked";
      return { status, subject: e.task_key ?? "Task", text: because(said ?? "asked you", text(p, "what")) };
    }
    case "run.drifted": {
      const what = p.stopped === true ? "was stopped, because it left its task" : "was told to go back to its task";
      return { status: "blocked", subject: e.task_key ?? "Task", text: because(what, text(p, "why")) };
    }
    case "run.circles": {
      const what = `was stopped, because the same error came back ${plural(Number(p.count) || 0, "time")}`;
      return { status: "failed", subject: e.task_key ?? "Task", text: because(what, text(p, "error")) };
    }
    case "message.sent":
      return { status: "running", subject: e.task_key ?? "Task", text: because("you said", text(p, "text")) };
    case "task.by_hand":
      return { status: "with_you", subject: e.task_key ?? "Task", text: p.action === "opened" ? "is with you, in a terminal" : "was given back by you" };
    case "note.added":
      return { status: "done", subject: e.task_key ?? "Note", text: because("left a note", text(p, "text")) };
    case "project_message.sent":
      return { status: "done", subject: e.task_key ?? "Message", text: because(`told ${text(p, "to") ?? "another project"}`, text(p, "text")) };
    case "project_message.received":
      return { status: "ready", subject: "Message", text: because(`from ${text(p, "from") ?? "another project"}`, text(p, "text")) };
    case "blocker.reported":
      return { status: "blocked", subject: e.task_key ?? "Task", text: because("cannot be done as it is", text(p, "what")) };
    default: {
      const [area = "", what = ""] = e.kind.split(".");
      const subject = area.charAt(0).toUpperCase() + area.slice(1);
      return { status: "todo", subject: (area === "task" && e.task_key) || subject, text: what.replaceAll("_", " ") };
    }
  }
}
