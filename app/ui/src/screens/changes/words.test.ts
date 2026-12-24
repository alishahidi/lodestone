import { expect, it } from "vitest";
import type { ChangePart, ChangeSet, LinkedTask, PartPlan, ProjectLink, TaskStatus } from "@/bindings";
import { aProject } from "@/test/data";
import { isNamed, suggest } from "./suggest";
import { isFinished, placeOf, stateOf, titleOf, waitsFor } from "./words";

const plan: PartPlan = { title: "Rename it", description: "", tags: [], size: "s", scope_paths: ["src/**"], context_files: [], acceptance_criteria: ["Done"], token_estimate: 1 };
const task = (status: TaskStatus): LinkedTask => ({ id: "t", project_id: "p", key: "BIL-1", title: "x", status });
const part = (project_id: string, waits_for: string[] = [], change: Partial<ChangePart> = {}): ChangePart => ({ project_id, why: "", plan, waits_for, in_circle: false, task: null, ...change });
const set = (state: ChangeSet["state"], parts: ChangePart[], change: Partial<ChangeSet> = {}): ChangeSet => ({
  id: "c", workspace_id: "w", request: "Rename amount\nin all", title: "", contract: "", state, problem: null, parts, talk: [], version: 1, created_at: 0, updated_at: 0, ...change,
});

it("finds a project by its name, however it is written, and not inside another word", () => {
  for (const text of ["in web-app.", "the Web App and", "web_app", "`web-app`", "web-app's table"]) expect(isNamed(text, "web-app"), text).toBe(true);
  for (const text of ["web-app-old", "my-web-app", "webapp", "a web application", ""]) expect(isNamed(text, "web-app"), text).toBe(false);
  expect(isNamed("the c++ (new) part", "c++ (new)")).toBe(true);
  expect(isNamed("anything", "-")).toBe(false);
});

it("chooses the projects that a request names, and those linked to the only one", () => {
  const projects = ["billing-api", "web-app", "mobile", "docs"].map((name) => aProject(name, "w", name));
  const link = (from_id: string, to_id: string, kind: ProjectLink["kind"]): ProjectLink => ({ id: from_id + to_id, from_id, to_id, kind, title: "", note: "", tasks: [], created_at: 0 });
  const links = [link("billing-api", "web-app", "api"), link("billing-api", "mobile", "events")];
  const chosen = (request: string) => [...suggest(request, projects, links)].map(([id, { why, isChosen }]) => `${isChosen ? "+" : "-"} ${id}: ${why}`);
  expect(chosen("Change something")).toEqual([]);
  expect(chosen("Rename it in billing-api")).toEqual(["+ billing-api: named in the request", "+ web-app: billing-api is an API it calls", "+ mobile: billing-api sends events to it"]);
  expect(chosen("Rename it in billing-api and docs")).toEqual(["+ billing-api: named in the request", "+ docs: named in the request", "- web-app: billing-api is an API it calls", "- mobile: billing-api sends events to it"]);
});

it("says when each project runs", () => {
  const places = (parts: ChangePart[]) => parts.map((p) => placeOf(p, parts, (id) => id));
  expect(places([part("lib"), part("api", ["lib"]), part("web", ["lib"])])).toEqual(["Runs first", "After lib, beside web", "After lib, beside api"]);
  expect(places([part("lib"), part("api", ["lib"]), part("web", ["lib", "api"])])).toEqual(["Runs first", "After lib", "After lib, api"]);
  expect(places([part("a"), part("b")])).toEqual(["Runs first, beside b", "Runs first, beside a"]);
  expect(places([part("a")])).toEqual([""]);
});

it("says how far a change set is", () => {
  const word = (change: ChangeSet, planning = false) => Object.values(stateOf({ change, planning })).join(": ");
  const same = part("docs", [], { plan: null });
  expect(word(set("planned", [part("a")]), true)).toBe("planning: planning");
  expect(word(set("described", [same]))).toBe("draft: not planned");
  expect(word(set("described", [same], { problem: "No answer" }))).toBe("failed: could not be planned");
  expect(word(set("planned", [part("a"), same]))).toBe("awaiting_approval: awaiting approval");
  expect(word(set("planned", [same]))).toBe("completed: nothing to change");
  const tasks = (...all: (TaskStatus | null)[]) => set("approved", [...all.map((s, i) => part(`${i}`, [], { task: s && task(s) })), same]);
  expect(word(tasks("todo", "todo"))).toBe("todo: not started");
  expect(word({ ...tasks("todo", "todo"), started_at: 1 })).toBe("todo: 0 of 2 done");
  // Somebody can also have started one of the projects alone.
  expect(word(tasks("done", "todo"))).toBe("todo: 1 of 2 done");
  expect(word(tasks("done", "verifying"))).toBe("in_progress: 1 of 2 done");
  expect(word(tasks("needs_human", "in_progress"))).toBe("needs_human: 0 of 2 done");
  expect(word(tasks("done", "skipped"))).toBe("done: 1 of 2 done");
  expect(isFinished(tasks("done", null))).toBe(true);
  expect(isFinished(tasks("done", "todo"))).toBe(false);
  expect(titleOf(set("described", []))).toBe("Rename amount");
});

it("says what a part waits for: only what comes before it and is not over", () => {
  const all = (first: TaskStatus) => set("approved", [part("lib", ["api"], { task: task(first) }), part("api", ["lib"], { task: task("todo") })]);
  const works = all("in_progress");
  const [lib, api] = works.parts;
  const name = (id: string) => `the ${id}`;
  expect(api && waitsFor(api, works, name)).toMatch(/^Waits for .+ in the lib\.$/);
  expect(lib && waitsFor(lib, works, name)).toBeNull();
  const done = all("done");
  expect(done.parts[1] && waitsFor(done.parts[1], done, name)).toBeNull();
});
