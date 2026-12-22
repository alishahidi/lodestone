import { describe, expect, it } from "vitest";
import type { Event } from "@/bindings";
import { describeActivity } from "./activity";

const ev = (kind: string, payload: Event["payload"] = {}): Event => ({
  id: "e",
  project_id: "p",
  task_id: null,
  kind,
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

  it("tells finished, stopped and failed runs apart", () => {
    const run = (exit_status: string) => describeActivity(ev("run.ended", { exit_status, error: null })).status;
    expect([run("success"), run("cancelled"), run("max_turns")]).toEqual(["done", "paused", "failed"]);
  });

  it("knows a created project", () => {
    expect(describeActivity(ev("project.changed", { action: "created" })).text).toBe("added to Lodestone");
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
