import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { create } from "zustand";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FinishedPlan, WorkNow } from "@/bindings";
import { waitingIn, whoNeedsYou } from "@/lib/waiting";
import { useLater } from "@/stores/later";
import { anAsk, aTask } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { NeedsBand } from "./NeedsBand";

const { commands } = vi.hoisted(() => ({ commands: { taskSkip: vi.fn(), taskAccept: vi.fn(), taskGet: vi.fn(), taskDiff: vi.fn(), taskRetry: vi.fn(), projectGoOn: vi.fn(), branchMerge: vi.fn(), permissionAnswer: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const reason = `Tests: 3 failed.\n${"A long line that says what went wrong. ".repeat(40)}\nThe last word is here.`;
const item = (n: number, change: Parameters<typeof aTask>[1] = {}) => ({
  task: aTask(n, { status: "needs_human", status_reason: reason, ...change }),
  project: "billing-api", run: null, reviews: [], over_estimate: false, unread: [], pausing: false, cancelling: false, circles: null,
});
const plan: FinishedPlan = { project_id: "p1", project: "billing-api", branch: "lodestone/rates", since: 5, is_seen: true, request_id: null, base: "main", finish: "merge" };
const nothing: WorkNow = { running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] };
/** Another look at the work. */
const useWork = create<{ work: Partial<WorkNow> }>()(() => ({ work: {} }));
const becomes = (work: Partial<WorkNow>) => act(() => useWork.setState({ work }));
function Screen() {
  const work = useWork((s) => s.work);
  const later = useLater((s) => s.plans);
  return (
    <main id="main" tabIndex={-1}>
      <NeedsBand waiting={waitingIn({ ...nothing, ...work }, later)} isNamed />
    </main>
  );
}
const show = (work: Partial<WorkNow>) => {
  useWork.setState({ work });
  return renderWithProviders(<Screen />, { path: "*" });
};
const ready = async (name: string) => {
  await waitFor(() => expect(screen.getByRole("button", { name })).not.toHaveAttribute("aria-disabled", "true"), { timeout: 2000 });
  return screen.getByRole("button", { name });
};

describe("What needs the user", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    localStorage.clear();
    useLater.setState({ plans: [] });
  });

  it("says why in full, and what can be done", async () => {
    show({ needs_you: [item(5, { title: "Round the `rate`" })] });
    const row = screen.getByRole("region", { name: "BIL-5 needs you" });
    expect(row.textContent).toContain(reason);
    expect(row).toHaveTextContent("BIL-5 Round the rate in billing-api");
    // Nothing of the reason is cut off by its look either.
    expect(row.querySelector("[class*=line-clamp], [class*=truncate]")).toBeNull();
    for (const name of ["Say something and try again", "Skip", "Mark as done"]) expect(within(row).getByRole("button", { name })).toBeInTheDocument();
    expect(within(row).getByRole("link", { name: "Open BIL-5" })).toHaveAttribute("href", "/p/p1/board?task=t5");
  });

  it("merges finished work after a second click, and says why when that is not possible", async () => {
    commands.branchMerge.mockRejectedValue({ code: "git", message: "You have changes that are not committed.", details: null });
    show({ finished: [plan] });
    const button = await ready("Merge lodestone/rates into main");
    await userEvent.click(button);
    expect(commands.branchMerge).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Merge lodestone/rates into main: Merge it now" }));
    expect(commands.branchMerge).toHaveBeenCalledWith("p1", "lodestone/rates", "main");
    expect(await screen.findByRole("alert")).toHaveTextContent("You have changes that are not committed.");
  });

  it("shows two, and all of them when asked", async () => {
    show({ asks: [anAsk()], needs_you: [item(5), item(6)], plans: [{ id: "p2", name: "web-app", since: 1 }] });
    const rows = () => screen.getAllByRole("region", { name: /asks$|\S needs you$/ }).map((r) => r.getAttribute("aria-label"));
    expect(rows()).toEqual(["BIL-1 asks", "BIL-5 needs you"]);
    const all = screen.getByRole("button", { name: "Show all 4" });
    await userEvent.click(all);
    expect(rows()).toEqual(["BIL-1 asks", "BIL-5 needs you", "BIL-6 needs you", "The plan of web-app needs you"]);
    await userEvent.click(screen.getByRole("button", { name: "Show the first 2" }));
    expect(rows()).toHaveLength(2);
  });

  it("answers the question of a session, and says whose it is", async () => {
    commands.permissionAnswer.mockResolvedValue(null);
    show({ asks: [anAsk()] });
    expect(screen.getByRole("region", { name: "BIL-1 asks" })).toHaveTextContent("BIL-1 asks to run a command");
    await userEvent.click(await ready("Allow once"));
    expect(commands.permissionAnswer).toHaveBeenCalledExactlyOnceWith("a1", true);
  });

  it("skips a task, and the keyboard goes on with what is left, then with the screen", async () => {
    commands.taskSkip.mockResolvedValue(aTask(5, { status: "skipped" }));
    show({ needs_you: [item(5), item(6)] });
    const row = screen.getByRole("region", { name: "BIL-5 needs you" });
    await waitFor(() => expect(within(row).getByRole("button", { name: "Skip" })).toHaveAttribute("aria-disabled", "false"), { timeout: 2000 });
    await userEvent.click(within(row).getByRole("button", { name: "Skip" }));
    await userEvent.click(within(screen.getByRole("dialog", { name: "Skip BIL-5?" })).getByRole("button", { name: "Skip" }));
    expect(commands.taskSkip).toHaveBeenCalledExactlyOnceWith("t5");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    becomes({ needs_you: [item(6)] });
    await waitFor(() => expect(screen.getByRole("region", { name: "Needs you" })).toHaveFocus());
    act(() => screen.getByRole("link", { name: "Open BIL-6" }).focus());
    becomes({});
    expect(screen.getByRole("main")).toHaveFocus();
  });

  it("offers to look at a finished plan, and leaves it out after Not now until more of it is over", async () => {
    show({ finished: [plan] });
    const row = screen.getByRole("region", { name: "The finished plan of billing-api needs you" });
    expect(row).toHaveTextContent("on the branch lodestone/rates, and not in your own branch yet");
    expect(within(row).getByRole("link", { name: /^Look at/ })).toHaveAttribute("href", "/p/p1/plan");
    await userEvent.click(await ready("Not now: the finished plan of billing-api"));
    expect(screen.queryByRole("region", { name: "Needs you" })).toBeNull();
    const later = useLater.getState().plans;
    expect(waitingIn({ ...nothing, finished: [plan] }, later)).toEqual([]);
    expect(waitingIn({ ...nothing, finished: [{ ...plan, since: 6 }] }, later)).toHaveLength(1);
    expect(localStorage.getItem("lodestone.laterPlans")).toContain("lodestone/rates");
  });

  it("leads from a finished request to its task, because it has no plan", () => {
    show({ finished: [{ ...plan, request_id: "t7" }] });
    const row = screen.getByRole("region", { name: "The finished request of billing-api needs you" });
    expect(within(row).getByRole("link", { name: /^Look at/ })).toHaveAttribute("href", "/p/p1/board?task=t7");
  });

  it("says when Lodestone cannot see whether a plan is merged", () => {
    show({ finished: [{ ...plan, is_seen: false }] });
    expect(screen.getByRole("region", { name: "Needs you" })).toHaveTextContent("Lodestone cannot see whether it is merged.");
  });
});

it("names who needs the user", () => {
  const work = { ...nothing, needs_you: [item(5), item(6), item(7)], finished: [plan] };
  expect(whoNeedsYou(waitingIn(work, []))).toBe("4 things need you: BIL-5, BIL-6, BIL-7 and 1 more");
  expect(whoNeedsYou(waitingIn({ ...nothing, needs_you: [item(5)] }, []))).toBe("1 thing needs you: BIL-5");
  expect(whoNeedsYou([])).toBe("");
});
