import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import type { Task } from "@/bindings";
import { ByHand } from "./ByHand";

const mocks = vi.hoisted(() => ({ taskByHand: vi.fn(), taskGiveBack: vi.fn(), projectGoOn: vi.fn(), projectGet: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const show = (status: Task["status"]) =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ByHand task={{ id: "t1", project_id: "p1", key: "BIL-1", status, tags: [] as string[] } as Task} />
    </QueryClientProvider>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  mocks.projectGet.mockResolvedValue({ id: "p1", status: "paused" });
  mocks.taskGiveBack.mockResolvedValue({});
  mocks.projectGoOn.mockResolvedValue({ id: "p1", status: "running" });
});

it("gives a task back first, and then goes on with it", async () => {
  show("with_you");
  fireEvent.click(screen.getByRole("button", { name: "Give it back" }));
  await waitFor(() => expect(mocks.projectGoOn).toHaveBeenCalledWith("p1", "t1"));
  expect(mocks.taskGiveBack).toHaveBeenCalledWith("t1");
});

it("does not go on when the terminal is still open", async () => {
  mocks.taskGiveBack.mockRejectedValue({ code: "not_ready", message: "The session of BIL-1 is still open in a terminal." });
  show("with_you");
  fireEvent.click(screen.getByRole("button", { name: "Give it back" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("still open in a terminal");
  expect(mocks.projectGoOn).not.toHaveBeenCalled();
});

it("offers nothing while Lodestone works on it", () => {
  show("in_progress");
  expect(screen.queryByRole("button")).toBeNull();
});
