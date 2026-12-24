import { describe, expect, it } from "vitest";
import type { Event } from "@/bindings";
import { describeActivity } from "./activity";

const ev = (kind: string, payload: Event["payload"] = {}, task_key: string | null = null): Event => ({
  id: "e",
  project_id: "p",
  task_id: task_key && "t",
  task_key,
  kind,
  source: "lodestone",
  payload,
  created_at: 0,
  updated_at: 0,
});

describe("describeActivity", () => {
  it("says a status change with its reason", () => {
    expect(describeActivity(ev("task.status_changed", { from: "verifying", to: "needs_human", reason: "Pick one" }))).toEqual({
      status: "needs_human",
      subject: "Task",
      text: "now needs human: Pick one",
    });
    expect(describeActivity(ev("project.status_changed", { to: "running", reason: null })).text).toBe("now running");
  });

  it("names a task by its key", () => {
    expect(describeActivity(ev("task.status_changed", { to: "done" }, "BIL-31")).subject).toBe("BIL-31");
    expect(describeActivity(ev("task.edited", {}, "BIL-31"))).toMatchObject({ subject: "BIL-31", text: "edited" });
    expect(describeActivity(ev("task.edited")).subject).toBe("Task");
  });

  it("tells finished, stopped and failed runs apart", () => {
    const run = (exit_status: string) => describeActivity(ev("run.ended", { exit_status, error: null })).status;
    expect([run("success"), run("cancelled"), run("max_turns")]).toEqual(["done", "paused", "failed"]);
  });

  it("says why a run got a cheaper model", () => {
    const line = describeActivity(ev("budget.threshold", { scope: "daily", percent: 71, from: "opus", to: "sonnet" }));
    expect(line.text).toBe("71% of today's budget is used, so a run uses sonnet instead of opus");
  });

  it("passes on what a session says about its task", () => {
    expect(describeActivity(ev("blocker.reported", { what: "rates.txt is missing" }, "BIL-31"))).toEqual({
      status: "blocked",
      subject: "BIL-31",
      text: "cannot be done as it is: rates.txt is missing",
    });
    expect(describeActivity(ev("permission.answered", { answer: "allowed", what: "docker ps" }, "BIL-31"))).toEqual({
      status: "done",
      subject: "BIL-31",
      text: "you allowed: docker ps",
    });
    expect(describeActivity(ev("run.drifted", { stopped: false, why: "It writes a game." }, "BIL-31")).text).toBe(
      "was told to go back to its task: It writes a game.",
    );
    expect(describeActivity(ev("run.drifted", { stopped: true, why: "It writes a game." }, "BIL-31")).text).toBe(
      "was stopped, because it left its task: It writes a game.",
    );
    expect(describeActivity(ev("run.circles", { error: "Cannot find DateRange", count: 3 }, "WEB-19"))).toEqual({
      status: "failed",
      subject: "WEB-19",
      text: "was stopped, because the same error came back 3 times: Cannot find DateRange",
    });
    expect(describeActivity(ev("note.added", { text: "The lint was red before." })).text).toBe("left a note: The lint was red before.");
  });

  it("says what projects tell each other", () => {
    expect(describeActivity(ev("project_message.received", { from: "shared-lib", task: "SHA-4", text: "Money.format is exported." }))).toEqual({
      status: "ready",
      subject: "Message",
      text: "from shared-lib: Money.format is exported.",
    });
    expect(describeActivity(ev("project_message.sent", { to: "billing-api", text: "Money.format is exported." }, "SHA-4"))).toEqual({
      status: "done",
      subject: "SHA-4",
      text: "told billing-api: Money.format is exported.",
    });
  });

  it("names the item of the library that changed", () => {
    expect(describeActivity(ev("library.changed", { action: "deleted", kind: "rule", name: "Java style" }))).toEqual({
      status: "done",
      subject: "Library",
      text: "Java style deleted",
    });
    expect(describeActivity(ev("library.applied", { action: "applied", files: 4 })).text).toBe("applied, 4 files changed");
    expect(describeActivity(ev("library.applied", { action: "undone", files: 1 })).text).toBe("undone, 1 file put back");
  });

  it("says in words what a run is for", () => {
    const text = (kind: string) => describeActivity(ev("run.started", { kind })).text;
    expect([text("execute"), text("verify"), text("summarize"), text("new_kind")]).toEqual([
      "started, work",
      "started, review",
      "started, file overview",
      "started",
    ]);
  });

  it("knows a created project", () => {
    expect(describeActivity(ev("project.changed", { action: "created" })).text).toBe("added to Lodestone");
  });

  it("counts the tasks of an approved plan", () => {
    expect(describeActivity(ev("plan.approved", { milestones: 1, tasks: 1 }))).toMatchObject({
      subject: "Plan",
      text: "approved, 1 task",
    });
    expect(describeActivity(ev("plan.approved", { milestones: 1, tasks: 1, change_set: "Rename amount" })).text).toBe(
      'approved, 1 task for "Rename amount" in several projects',
    );
  });

  it("stays readable for unknown kinds and odd payloads", () => {
    expect(describeActivity(ev("skill.was_installed", null))).toEqual({
      status: "todo",
      subject: "Skill",
      text: "was installed",
    });
    expect(describeActivity(ev("task.status_changed", { to: "toString" })).text).toBe("changed status");
  });
});
