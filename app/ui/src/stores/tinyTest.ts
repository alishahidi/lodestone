import { create } from "zustand";
import { commands, events, type DebugRunResult, type RunnerEvent } from "@/bindings";
import type { LogLine } from "@/components/LogStream";
import { formatClock } from "@/lib/format";

/** Kind and readable text for one runner event, or null to leave it out of the log. */
export function describeEvent(ev: RunnerEvent): Pick<LogLine, "kind" | "text" | "tone"> | null {
  if (ev.kind === "warning") return { kind: "warn", text: ev.message };
  if (ev.kind !== "stream") return null;
  const e = ev.event;
  switch (e.type) {
    case "init":
      return { kind: "start", text: `session started, model ${e.model ?? "unknown"}` };
    case "text":
      return { kind: "text", text: e.text, tone: "say" };
    case "tool_use":
      return { kind: "tool", text: e.name };
    case "tool_result":
      return e.is_error ? { kind: "error", text: e.content.slice(0, 200) } : { kind: "tool", text: "finished" };
    case "result":
      return { kind: "end", text: e.subtype.replaceAll("_", " ") };
    default:
      return null;
  }
}

/** Where the tiny test stands. */
export type TestRun =
  | { state: "idle" }
  | { state: "running" }
  | { state: "finished"; result: DebugRunResult; seconds: number }
  | { state: "error"; error: unknown };

interface TinyTest {
  run: TestRun;
  lines: LogLine[];
  runId: string | null;
  /** Starts the test, unless one is running. */
  start: () => Promise<void>;
}

/**
 * The tiny test of the Debug screen. It lives outside the screen, because the run goes on, and costs tokens, while the
 * user looks at something else.
 */
export const useTinyTest = create<TinyTest>((set, get) => ({
  run: { state: "idle" },
  lines: [],
  runId: null,
  start: async () => {
    if (get().run.state === "running") return;
    const runId = `debug-${Date.now()}`;
    const started = performance.now();
    set({ run: { state: "running" }, lines: [], runId });
    try {
      await listen();
      const result = await commands.debugHelloRun(runId);
      set({ run: { state: "finished", result, seconds: (performance.now() - started) / 1000 } });
    } catch (error) {
      set({ run: { state: "error", error } });
    }
  },
}));

function addLines(runId: string, runnerEvents: RunnerEvent[]) {
  if (runId !== useTinyTest.getState().runId) return;
  const time = formatClock(Date.now());
  const described = runnerEvents.map(describeEvent).filter((l) => l !== null);
  useTinyTest.setState(({ lines }) => ({
    lines: [...lines, ...described.map((l, i) => ({ ...l, time, id: `${lines.length + i}` }))],
  }));
}

let listening: Promise<unknown> | null = null;

/** Listens to run output from the first test on. It never stops: the last lines can arrive after the result. */
function listen(): Promise<unknown> {
  listening ??= events.runOutput
    .listen(({ payload }) => addLines(payload.run_id, payload.events))
    .catch((error: unknown) => {
      listening = null; // so the next test tries again
      throw error;
    });
  return listening;
}
