import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type AskedStep, type Understood, type WalkView } from "@/bindings";
import { installMockIpc } from "./ipc";

beforeEach(() => installMockIpc());
afterEach(() => clearMocks());

const P = "pr0004";
const asked = (steps: AskedStep[], more: Partial<Understood> = {}): Understood => ({
  kind: "fix", place: "current", branch: null, gives: "", question: null,
  steps: steps.map((step) => ({ step, words: "Do it", quote: "do it", branch: step === "get" ? "develop" : null })),
  ...more,
});
const start = async (request: string, understood: Understood) => {
  await commands.projectTrust(P);
  const { walk } = await commands.walkStart({ project_id: P, request, understood, way: "normal", branch: null, ends: null, waits: false });
  return walk.id;
};
/** The request when it stands still for the user, or is over. */
const still = (id: string) =>
  vi.waitFor(async () => {
    const view = (await commands.walkList(P)).find((v) => v.walk.id === id) as WalkView;
    expect(["needs_you", "done"]).toContain(view.walk.state);
    return view;
  }, { timeout: 15_000, interval: 50 });

it("asks once before a change that stands after an answer", async () => {
  const id = await start("Explain the rate, then round it", asked(["answer", "change"]));
  const asks = { kind: "change", state: "needs_you", agreed: false, task_id: null, note: "The answer is above. Shall this change still be made?" };
  expect((await still(id)).walk.steps[1]).toMatchObject(asks);
  await commands.walkGoOn(id, false);
  expect((await still(id)).walk.steps[1]).toMatchObject(asks);
  await commands.walkGoOn(id, true);
  expect((await still(id)).walk.steps[1]).toMatchObject({ state: "done", agreed: true });
}, 30_000);

it("asks after tests that passed, and goes on after tests that failed", async () => {
  const passed = await start("Run the tests, and if they fail fix them", asked(["test", "change"]));
  expect((await still(passed)).walk.steps[1]).toMatchObject({ state: "needs_you", note: "The tests passed. Shall this change still be made?" });
  const failed = await start("Run the tests, and if they fail fix them. It breaks", asked(["test", "change"]));
  expect((await still(failed)).walk.steps.map((s) => s.state)).toEqual(["failed", "done"]);
}, 30_000);

it("does not call a merge ready when a linked project could not be read", async () => {
  const projects = [{ name: "web-app", changes: false, why: "It shows the rates." }];
  const id = await start("merge develop, web-app is unreadable", asked(["get"], { projects }));
  const view = await still(id);
  expect(view.verdict).toBe("look");
  expect(view.why).toContain("web-app could not be read.");
}, 30_000);
