import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { LinkedProject, StepKind, WalkStep, WalkView } from "@/bindings";
import { pointsOf } from "@/lib/talk";
import { aProject } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Ask, You, type TalkActs } from "./Messages";

const { commands } = vi.hoisted(() => ({ commands: { walkGoOn: vi.fn(), walkLeaveOut: vi.fn(), mergeDraft: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const acts: TalkActs = { project: aProject("p1", "w1", "billing-api"), onShow: vi.fn(), onAnother: vi.fn() };
const step = (kind: StepKind, more: Partial<WalkStep> = {}): WalkStep => ({ kind, state: "done", words: "", note: null, run_id: null, task_id: null, checks: [], files: [], commits: 0, safety: null, ...more });
const aView = (steps: WalkStep[], more: Partial<WalkView["walk"]> = {}): WalkView => ({
  walk: { id: "w1", project_id: "p1", request: "Is the rate right? Then round it", state: "needs_you", steps, way: "normal", talk: [], created_at: 1, updated_at: 1, ...more },
  verdict: null,
  why: [],
});
const showAsk = (view: WalkView) => {
  const point = pointsOf(view).find((p) => p.kind === "ask");
  if (!point) throw new Error("nothing is asked");
  return renderWithProviders(<Ask point={point} acts={acts} isLast />);
};
const showYou = (view: WalkView) => renderWithProviders(<You point={{ kind: "you", key: "you", view, isAside: false }} acts={acts} isFirst isLast />);

beforeEach(() => {
  vi.resetAllMocks();
  commands.mergeDraft.mockResolvedValue(null);
  commands.walkGoOn.mockResolvedValue(null);
  commands.walkLeaveOut.mockResolvedValue(null);
});

it("asks before it makes a change that stands after an answer", async () => {
  const waits = step("change", { state: "needs_you", agreed: false, note: "The answer is above. Shall this change still be made?" });
  const { unmount } = showAsk(aView([step("answer", { note: "Yes." }), waits]));
  expect(screen.getByText("The answer is above. Shall this change still be made?")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Make the change" }));
  // Only a yes is a yes: just going on would ask again.
  await waitFor(() => expect(commands.walkGoOn).toHaveBeenCalledWith("w1", true));
  unmount();
  showAsk(aView([step("answer", { note: "Yes." }), waits]));
  await userEvent.click(screen.getByRole("button", { name: "Leave it out" }));
  await waitFor(() => expect(commands.walkLeaveOut).toHaveBeenCalledWith("w1"));
});

it("does not ask for a yes again when the change could not begin", async () => {
  showAsk(aView([step("answer"), step("change", { state: "needs_you", agreed: true, note: "Your folder stays where it is." })]));
  expect(screen.queryByRole("button", { name: "Make the change" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(commands.walkGoOn).toHaveBeenCalledWith("w1", false));
});

it("says that a project was read only when it was", () => {
  const config: LinkedProject = { id: "p2", name: "billing-config", why: "It has the settings." };
  const merge = { from: "staging", into: "main", ours: "a", commit: "b" };
  const says = (view: WalkView, words: string) => {
    const { unmount } = showYou(view);
    expect(screen.getByRole("list", { name: "Other projects" })).toHaveTextContent(words);
    unmount();
  };
  const why = "billing-config. It has the settings.";
  says(aView([step("answer")], { linked: [config] }), `Named, but not read: ${why}`);
  says(aView([step("answer")], { linked: [{ ...config, changes: true }] }), `Not changed from here: ${why}`);
  says(aView([step("fits")], { linked: [config], merge }), `Also read: ${why}`);
  says(aView([step("fits", { state: "waiting" })], { linked: [config], merge, state: "running" }), `Also reads: ${why}`);
  says(aView([step("fits", { state: "skipped" })], { linked: [config], merge }), `Named, but not read: ${why}`);
  const unread = [{ project: "billing-config", words: "Claude Code did not read billing-config: you did not say yet that you trust it." }];
  says(aView([step("fits"), step("safe", { unread })], { linked: [config], merge }), `Not read by Claude Code: ${why}`);
  const gone = [{ project: "billing-config", words: "billing-config could not be read." }];
  says(aView([step("fits", { unread: gone }), step("safe", { unread })], { linked: [config], merge }), `Named, but not read: ${why}`);
});
