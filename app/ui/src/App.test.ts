import { describe, expect, it } from "vitest";
import { startPath } from "./App";

describe("startPath", () => {
  it("sends the user to Setup until requirements are met", () => {
    expect(startPath(false, ["a"], "a")).toBe("/setup");
  });
  it("reopens the last workspace", () => {
    expect(startPath(true, ["a", "b"], "b")).toBe("/w/b");
  });
  it("falls back to the first workspace when the last one is gone", () => {
    expect(startPath(true, ["a", "b"], "deleted")).toBe("/w/a");
    expect(startPath(true, ["a"], null)).toBe("/w/a");
  });
  it("opens the list when there are no workspaces", () => {
    expect(startPath(true, [], "a")).toBe("/workspaces");
  });
});
