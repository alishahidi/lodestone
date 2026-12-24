import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { create } from "zustand";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { WorkNow } from "@/bindings";
import { waitingIn, whoNeedsYou } from "@/lib/waiting";
import { anAsk, aTask } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { NeedsBand } from "./NeedsBand";

const { commands } = vi.hoisted(() => ({ commands: { taskSkip: vi.fn(), taskAccept: vi.fn(), taskGet: vi.fn(), taskDiff: vi.fn(), taskRetry: vi.fn(), projectGoOn: vi.fn(), permissionAnswer: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const reason = `Tests: 3 failed.\n${"A long line that says what went wrong. ".repeat(40)}\nThe last word is here.`;
const item = (n: number, change: Parameters<typeof aTask>[1] = {}) => ({
  task: aTask(n, { status: "needs_human", status_reason: reason, ...change }),
  project: "billing-api", run: null, reviews: [], over_estimate: false, unread: [], pausing: false, cancelling: false, circles: null,
});
const nothing: WorkNow = { running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] };
/** Another look at the work. */
const useWork = create<{ work: Partial<WorkNow> }>()(() => ({ work: {} }));
const becomes = (work: Partial<WorkNow>) => act(() => useWork.setState({ work }));
function Screen() {
  const work = useWork((s) => s.work);
  return (
    <main id="main" tabIndex={-1}>
      <NeedsBand waiting={waitingIn({ ...nothing, ...work })} isNamed />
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
  });

  it("says why in full, and what can be done", async () => {
    show({ needs_you: [item(5, { title: "Round the `rate`" })] });
    const row = screen.getByRole("region", { name: "BIL-5 needs you" });
    expect(row.textContent).toContain(reason);
    expect(row).toHaveTextContent("BIL-5 Round the rate in billing-api");
    // Nothing of the reason is cut off by its look either.
    expect(row.querySelector("[class*=line-clamp], [class*=truncate]")).toBeNull();
    expect(within(row).getByRole("button", { name: "Say something and try again" })).toBeInTheDocument();
    await userEvent.click(await ready("More for BIL-5"));
    for (const name of [/^Skip/, /^Mark as done/, /^Open/]) expect(screen.getByRole("menuitem", { name })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(within(row).getByRole("link", { name: "BIL-5" })).toHaveAttribute("href", "/p/p1/board?task=t5");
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
    // A click that was meant for what was there before opens nothing.
    await userEvent.click(within(row).getByRole("button", { name: "More for BIL-5" }));
    expect(screen.queryByRole("menu")).toBeNull();
    await userEvent.click(await ready("More for BIL-5"));
    await userEvent.click(screen.getByRole("menuitem", { name: /^Skip/ }));
    await userEvent.click(within(screen.getByRole("dialog", { name: "Skip BIL-5?" })).getByRole("button", { name: "Skip" }));
    expect(commands.taskSkip).toHaveBeenCalledExactlyOnceWith("t5");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    becomes({ needs_you: [item(6)] });
    await waitFor(() => expect(screen.getByRole("region", { name: "Needs you" })).toHaveFocus());
    act(() => screen.getByRole("link", { name: "BIL-6" }).focus());
    becomes({});
    expect(screen.getByRole("main")).toHaveFocus();
  });

});

it("names who needs the user", () => {
  const work = { ...nothing, needs_you: [item(5), item(6), item(7), item(8)] };
  expect(whoNeedsYou(waitingIn(work))).toBe("4 things need you: BIL-5, BIL-6, BIL-7 and 1 more");
  expect(whoNeedsYou(waitingIn({ ...nothing, needs_you: [item(5)] }))).toBe("1 thing needs you: BIL-5");
  expect(whoNeedsYou([])).toBe("");
});
