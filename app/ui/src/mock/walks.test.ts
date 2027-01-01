import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type AskedStep, type Understood, type WalkView } from "@/bindings";
import { installMockIpc } from "./ipc";
import { handleWalks, walkDb, type WalkAround } from "./walks";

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

it("does not call it ready either when Claude Code could not read one", async () => {
  const projects = [{ name: "web-app", changes: false, why: "It shows the rates." }];
  const id = await start("merge develop, is it safe? web-app is untrusted", asked(["get", "answer"], { projects }));
  const view = await still(id);
  expect(view.verdict).toBe("look");
  expect(view.why).toContain("Claude Code did not read web-app: you did not say yet that you trust it.");
}, 30_000);

it("takes a yes only for the step where the request stands", async () => {
  const around: WalkAround = { here: "fix/access", isWaiting: false, once: new Set(), makeBranch: vi.fn(), idOf: () => undefined, makeTask: () => "t1", taskOf: () => ({ status: "done", why: null }), pauseTask: vi.fn(), skipTask: vi.fn(), resumeTask: vi.fn(), isTrusted: () => true, saveDocument: vi.fn(), keepClash: vi.fn(), isClashLeft: () => false };
  const db = walkDb();
  const isStill = () => vi.waitFor(() => expect(db.running.size).toBe(0), { timeout: 15_000 });
  handleWalks(db, around, "walk_start", { walk: { project_id: P, request: "Test it, fix it, merge it. It breaks", understood: asked(["test", "change", "get"]), way: "normal", branch: null, ends: null, waits: false } });
  await isStill();
  const { walk } = db.all[0]!;
  // The tests could not run again, and the old question is still on the screen.
  walk.steps.forEach((s) => Object.assign(s, { state: "waiting", checks: [], task_id: null }));
  Object.assign(walk.steps[0]!, { state: "needs_you" });
  Object.assign(walk.steps[1]!, { state: "needs_you", agreed: false });
  handleWalks(db, around, "walk_go_on", { id: walk.id, isSure: true });
  await isStill();
  expect(db.all[0]).toMatchObject({ verdict: "not_ready", walk: { state: "needs_you" } });
  expect(walk.steps.at(-1)).toMatchObject({ kind: "land", state: "needs_you" });
  handleWalks(db, around, "walk_go_on", { id: walk.id, isSure: true });
  await isStill();
  expect(walk.steps.at(-1)).toMatchObject({ kind: "land", state: "done" });
}, 30_000);

it.each([{ steps: ["get", "answer", "change"] }, { steps: ["answer", "get", "change"] }] satisfies { steps: AskedStep[] }[])("asks after the answer about a merge: $steps", async ({ steps }) => {
  const id = await start("Merge develop, tell me whether it is safe, then round the rate", asked(steps));
  await still(id);
  await commands.walkGoOn(id, true);
  const { walk } = await still(id);
  expect(walk.steps.find((s) => s.kind === "land")).toMatchObject({ state: "done" });
  expect(walk.steps.at(-1)).toMatchObject({ kind: "change", state: "needs_you", note: "The answer is above. Shall this change still be made?" });
}, 30_000);

it("takes the old question away while the tests run again", async () => {
  const id = await start("Run the tests, and if they fail fix them", asked(["test", "change"]));
  await still(id);
  await commands.walkRepeat(id, 0);
  const view = (await commands.walkList(P)).find((v) => v.walk.id === id);
  expect(view?.walk.steps[1]).toMatchObject({ state: "waiting", note: null, agreed: null });
  expect((await still(id)).walk.steps[1]).toMatchObject({ state: "needs_you", agreed: false });
}, 30_000);

it("skips the task of a step that is left out, and keeps one that is done", async () => {
  for (const [status, becomes] of [["needs_human", "skipped"], ["done", "done"]] as const) {
    const skipTask = vi.fn();
    const around: WalkAround = { here: "fix/access", isWaiting: false, once: new Set(), makeBranch: vi.fn(), idOf: () => undefined, makeTask: () => "t1", taskOf: () => ({ status, why: "The work passed every check." }), pauseTask: vi.fn(), skipTask, resumeTask: vi.fn(), isTrusted: () => true, saveDocument: vi.fn(), keepClash: vi.fn(), isClashLeft: () => false };
    const db = walkDb();
    handleWalks(db, around, "walk_start", { walk: { project_id: P, request: "Round it", understood: asked(["change"]), way: "normal", branch: null, ends: null, waits: false } });
    await vi.waitFor(() => expect(db.running.size).toBe(0), { timeout: 15_000 });
    const { walk } = db.all[0]!;
    Object.assign(walk, { state: "needs_you" });
    Object.assign(walk.steps[0]!, { state: "needs_you", task_id: "t1" });
    handleWalks(db, around, "walk_leave_out", { id: walk.id });
    expect(walk.steps[0]!.state).toBe(becomes);
    expect(skipTask).toHaveBeenCalledTimes(status === "done" ? 0 : 1);
  }
}, 30_000);
