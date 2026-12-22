import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunnerEvent } from "@/bindings";
import { healthy, missing } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { describeEvent, useTinyTest } from "@/stores/tinyTest";
import { DebugScreen, diagnostics } from "./DebugScreen";

const mocks = vi.hoisted(() => ({ healthCheck: vi.fn(), debugHelloRun: vi.fn() }));
type OnOutput = (event: { payload: { run_id: string; events: RunnerEvent[] } }) => void;
const output = vi.hoisted(() => ({ listeners: new Set<OnOutput>() }));
vi.mock("@/bindings", () => ({
  commands: mocks,
  events: {
    runOutput: {
      listen: (onOutput: OnOutput) => {
        output.listeners.add(onOutput);
        return Promise.resolve(() => output.listeners.delete(onOutput));
      },
    },
  },
}));

/** Sends one line of a run, as the backend does. */
function say(run_id: string, text: string) {
  const events: RunnerEvent[] = [{ kind: "stream", event: { type: "text", message_id: "m", text } }];
  act(() => output.listeners.forEach((listener) => listener({ payload: { run_id, events } })));
}

const usage = { input_tokens: 10, output_tokens: 5, cache_read_tokens: 14_000, cache_write_tokens: 0, cost_usd: 0.0053 };

describe("describeEvent", () => {
  it("renders tool calls and errors, and hides usage", () => {
    expect(
      describeEvent({
        kind: "stream",
        event: { type: "tool_use", id: "t1", name: "Read", input: {}, message_id: "m", parent_tool_use_id: null },
      }),
    ).toEqual({ kind: "tool", text: "Read" });
    expect(
      describeEvent({ kind: "stream", event: { type: "tool_result", tool_use_id: "t1", is_error: true, content: "no" } }),
    ).toEqual({ kind: "error", text: "no" });
    expect(describeEvent({ kind: "usage", usage })).toBeNull();
  });
});

describe("diagnostics", () => {
  it("leaves the user's home folder out", () => {
    const text = diagnostics(
      { ...healthy, claude: { ...healthy.claude, problem: "No program at /home/you/x." } },
      "/home/you",
    );
    expect(text).toContain("Claude Code: 2.1.353, ~/.local/bin/claude");
    expect(text).not.toContain("/home/you");
  });
});

describe("DebugScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    useTinyTest.setState(useTinyTest.getInitialState());
  });

  it("logs its own run only, and keeps it while another screen is open", async () => {
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.debugHelloRun.mockReturnValue(new Promise(() => undefined));
    const { unmount } = renderWithProviders(<DebugScreen />);
    await screen.findByText(/2\.1\.353/);
    await userEvent.click(screen.getByRole("button", { name: "Run a tiny test" }));
    await waitFor(() => expect(mocks.debugHelloRun).toHaveBeenCalledOnce());
    const id = mocks.debugHelloRun.mock.calls[0]?.[0] as string;
    unmount();
    say(id, "hello");
    say("another-run", "not mine");

    renderWithProviders(<DebugScreen />);
    await screen.findByText(/2\.1\.353/);
    expect(screen.getByText("Waiting for a reply")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Run a tiny test" })).toBeDisabled();
    expect(useTinyTest.getState().lines.map((l) => l.text)).toEqual(["hello"]);
  });

  it("runs the tiny test and shows its result", async () => {
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.debugHelloRun.mockResolvedValue({
      run_id: "x",
      log_path: "/tmp/x",
      outcome: { exit_status: "success", usage, stderr_tail: "" },
    });
    renderWithProviders(<DebugScreen />);
    await screen.findByText(/2\.1\.353/);
    await userEvent.click(screen.getByRole("button", { name: "Run a tiny test" }));
    expect(await screen.findByText("Claude Code replied")).toBeInTheDocument();
    expect(screen.getByText("14k")).toBeInTheDocument();
  });

  it("shows why a run failed", async () => {
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.debugHelloRun.mockRejectedValue({ code: "io", message: "Could not create the folder.", details: "EACCES" });
    renderWithProviders(<DebugScreen />);
    await screen.findByText(/2\.1\.353/);
    await userEvent.click(screen.getByRole("button", { name: "Run a tiny test" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not create the folder.");
  });

  it("does not offer a run without Claude Code", async () => {
    mocks.healthCheck.mockResolvedValue(missing);
    renderWithProviders(<DebugScreen />);
    await screen.findByText("Claude Code was not found on this computer.");
    expect(screen.getByRole("button", { name: "Run a tiny test" })).toBeDisabled();
  });
});
