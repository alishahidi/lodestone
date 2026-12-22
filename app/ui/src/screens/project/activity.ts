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
  const stopped = exit === "cancelled" || exit === "interrupted" || exit === "budget_stopped";
  const what = `ended, ${exit.replaceAll("_", " ")}`;
  return { status: stopped ? "paused" : "failed", subject: "Run", text: because(what, text(p, "error")) };
}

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
    case "plan.approved":
      return { status: "done", subject: "Plan", text: `approved, ${plural(Number(p.tasks) || 0, "task")}` };
    case "decision.logged":
      return { status: "done", subject: "Decision", text: text(p, "title") ?? "recorded" };
    default: {
      const [area = "", what = ""] = e.kind.split(".");
      const subject = area.charAt(0).toUpperCase() + area.slice(1);
      return { status: "todo", subject: (area === "task" && e.task_key) || subject, text: what.replaceAll("_", " ") };
    }
  }
}
