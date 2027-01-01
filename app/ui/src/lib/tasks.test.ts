import { expect, it } from "vitest";
import { isTakenOut } from "./tasks";

it("knows work that the user took out of the folder again", () => {
  const taken = { status: "skipped", commit_sha: "a1", status_reason: "You took it out of your folder." } as const;
  expect(isTakenOut(taken)).toBe(true);
  // One that was only skipped has no reason, and one that waits for its branch was never in the folder.
  expect(isTakenOut({ ...taken, status_reason: null })).toBe(false);
  expect(isTakenOut({ ...taken, commit_sha: null })).toBe(false);
  for (const status of ["needs_human", "failed", "in_progress", "done"] as const) expect(isTakenOut({ ...taken, status })).toBe(false);
});
