import { describe, expect, it } from "vitest";
import type { Event } from "@/bindings";
import { describeActivity } from "./ProjectScreen";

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
  it("uses the task title and the new status", () => {
    const d = describeActivity(ev("task.status_changed", { title: "Theme tokens", to: "needs_human" }));
    expect(d.text).toBe("Theme tokens");
    expect(d.detail).toBe("→ Needs human");
    expect(d.tone).toBe("human");
  });

  it("shortens commit hashes", () => {
    expect(describeActivity(ev("commit.created", { sha: "25d4c9f0123456" })).detail).toBe("25d4c9f");
  });

  it("falls back to a readable kind for unknown events", () => {
    const d = describeActivity(ev("budget.warned", null));
    expect(d.text).toBe("Budget warned");
    expect(d.tone).toBe("muted");
  });
});
