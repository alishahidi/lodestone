import { afterEach, expect, it, vi } from "vitest";
import { useTaskRuns } from "./tasks";

vi.mock("@/bindings", () => ({ events: {} }));
afterEach(() => vi.useRealTimers());

it("counts the time of an attempt from its first step, whatever Claude Code does while it is prepared", () => {
  vi.useFakeTimers();
  const { setProgress } = useTaskRuns.getState();
  const startedAt = () => useTaskRuns.getState().runs.t1!.startedAt;
  setProgress("t1", { attempt: 1, step: "preparing", activity: null });
  const first = startedAt();
  vi.advanceTimersByTime(90_000);
  setProgress("t1", { attempt: 1, step: "preparing", activity: { kind: "thinking" } });
  setProgress("t1", { attempt: 1, step: "working", activity: null });
  expect(startedAt()).toBe(first);
  // Stopped, and started again: the same attempt from its beginning.
  setProgress("t1", { attempt: 1, step: "preparing", activity: null });
  expect(startedAt()).toBe(first + 90_000);
});
