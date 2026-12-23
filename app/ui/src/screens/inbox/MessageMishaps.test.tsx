import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type MessageState, type ProjectMessage, type TaskStatus } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { InboxScreen } from "./InboxScreen";
import { whatHappens } from "./messageWords";

const show = () =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter initialEntries={["/w/ws0001/inbox"]}>
        <Routes>
          <Route path="/w/:ws/inbox" element={<InboxScreen />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );

beforeEach(() => installMockIpc());
afterEach(async () => {
  cleanup();
  // It stops listening a moment later, which needs the stand-in.
  await new Promise((done) => setTimeout(done));
  vi.restoreAllMocks();
  clearMocks();
});

const told = (state: MessageState, from: TaskStatus): ProjectMessage => ({
  id: "m", to_id: "b", text: "x", sent_at: 0, state,
  from: { id: "t", project_id: "p", key: "SHA-9", title: "Count", status: from },
  readers: [{ id: "r", project_id: "b", key: "BIL-32", title: "Add keys", status: "in_progress" }],
  on_its_way: [],
});

it("names the task that was sent a message that is still held", () => {
  expect(whatHappens(told("held", "in_progress"), "billing-api")).toContain("BIL-32");
});

it("names the task that was told a message before it was dismissed", () => {
  expect(whatHappens(told("dismissed", "done"), "billing-api")).toContain("BIL-32");
});

it("does not say that a skipped task's message was told to nobody when somebody was told it", () => {
  expect(whatHappens(told("dismissed", "skipped"), "billing-api")).toContain("BIL-32");
});

it("says that a task took its message back, and who was told it", () => {
  expect(whatHappens(told("taken_back", "in_progress"), "billing-api")).toBe("Told to BIL-32. SHA-9 does not say this any more. No other task is told it.");
});

it("offers nothing to do with a message that was taken back", async () => {
  const [first] = await commands.messageList("ws0001");
  vi.spyOn(commands, "messageList").mockResolvedValue([{ ...first!, ...told("taken_back", "in_progress") }]);
  show();
  await userEvent.click(await screen.findByText(/^\d+ done$/));
  await userEvent.click(await screen.findByRole("button", { name: /, taken back, / }));
  const buttons = within(await screen.findByRole("dialog")).getAllByRole("button");
  expect(buttons.map((b) => b.textContent)).toEqual(["Close"]);
});

it("does not say that nothing waits when the messages could not be read", async () => {
  vi.spyOn(commands, "inboxList").mockResolvedValue([]);
  vi.spyOn(commands, "messageList").mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
  show();
  expect(await screen.findByText("Could not load the messages between projects")).toBeInTheDocument();
  await screen.findByRole("region", { name: "Waiting" });
  expect(screen.queryByText("Nothing waits for you.")).toBeNull();
});
