import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { Toaster, toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type ProjectMessage } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { useFollowWork } from "@/queries/hooks";
import { InboxScreen } from "./InboxScreen";
import { whatHappens } from "./messageWords";

const WS = "ws0001";
/** The frame of the app does this for every screen. */
function Follow() {
  useFollowWork();
  return null;
}
let client: QueryClient;
const show = () => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[`/w/${WS}/inbox`]}>
        <main id="main" tabIndex={-1}>
          <Routes>
            <Route path="/w/:ws/inbox" element={<InboxScreen />} />
          </Routes>
        </main>
      </MemoryRouter>
      <Toaster />
      <Follow />
    </QueryClientProvider>,
  );
};
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const click = async (name: string | RegExp) => userEvent.click(await button(name));
const waiting = () => screen.findByRole("region", { name: "Waiting" });
/** The message about the amounts, for billing-api. */
const amounts = async () => {
  const found = (await commands.messageList(WS)).find((m) => m.text.startsWith("amount became"));
  if (!found) throw new Error("the example is there");
  return found;
};

beforeEach(() => installMockIpc());
afterEach(async () => {
  cleanup();
  await new Promise((done) => setTimeout(done));
  toast.dismiss();
  vi.restoreAllMocks();
  clearMocks();
});

it("lists what projects told each other, with a word for how far each one is", async () => {
  show();
  const list = await waiting();
  const first = await within(list).findByRole("button", { name: /^Message from shared-lib, waits for a task/ });
  expect(first).toHaveTextContent("to billing-api: amount became amountMinor");
  expect(within(list).getByRole("button", { name: /^Message from billing-api, held/ })).toHaveTextContent("to web-app");
  expect(within(list).getByText("architecture-chat.txt")).toBeInTheDocument();
  await userEvent.click(screen.getByText("2 done"));
  await click(/^Message from shared-lib, read/);
  expect(await screen.findByText("Told to BIL-31. Later tasks can look it up.")).toBeInTheDocument();
  // What was read cannot be taken back, but it can be told again.
  expect(screen.queryByRole("button", { name: "Dismiss" })).not.toBeInTheDocument();
  await click("Tell the next task");
  expect(await screen.findByText(/^The next task of billing-api that starts is told this, as information/)).toBeInTheDocument();
});

it("keeps the message open that is read, also when a newer one arrives", async () => {
  const all = await commands.messageList(WS);
  const list = vi.spyOn(commands, "messageList").mockResolvedValue(all);
  show();
  const [open] = await screen.findAllByRole("region", { name: /^Message from (?!another)/ });
  const name = open?.getAttribute("aria-label") ?? "";
  const newer: ProjectMessage = { ...(await amounts()), id: "newer", text: "Something else changed.", sent_at: Date.now() + 1000 };
  list.mockResolvedValue([...all, newer]);
  await act(() => client.invalidateQueries());
  expect(await screen.findByText(/Something else changed/)).toBeInTheDocument();
  expect(screen.getByRole("region", { name })).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name })).queryByText(/Something else changed/)).not.toBeInTheDocument();
});

it("dismisses a message, and brings it back", async () => {
  show();
  await click(/^Message from shared-lib, waits for a task/);
  const dialog = await screen.findByRole("region", { name: "Message from shared-lib to billing-api" });
  expect(within(dialog).getByRole("region", { name: "The message" })).toHaveTextContent("Money.fromMajor() still takes the old numbers.");
  expect(dialog).toHaveTextContent("SHA-9, Count money in minor units");
  await click("Dismiss");
  await waitFor(() => expect(screen.queryByRole("region", { name: "Message from shared-lib to billing-api" })).not.toBeInTheDocument());
  await userEvent.click(await screen.findByText("3 done"));
  expect((await amounts()).state).toBe("dismissed");
  await click(/^Message from shared-lib, dismissed/);
  expect(await screen.findByText("You dismissed it. No other task is told it.")).toBeInTheDocument();
  await click("Tell the next task");
  await waitFor(async () => expect((await amounts()).state).toBe("waiting"));
});

it("sends a message to a task that runs only when the user says so", async () => {
  show();
  await click(/^Message from shared-lib, waits for a task/);
  expect((await amounts()).readers).toEqual([]);
  await click("Send to BIL-32 now");
  expect(await screen.findByText("BIL-32 reads it after the step that runs now.")).toBeInTheDocument();
  expect(await screen.findByText(/^You sent it to BIL-32, not read there yet\. The next task/)).toBeInTheDocument();
  // Its session reads it a few seconds later.
  expect(await screen.findByText(/^Told to BIL-32, but no task that was told it is done yet/, {}, { timeout: 4000 })).toBeInTheDocument();
  // It is told once.
  await waitFor(() => expect(screen.queryByRole("button", { name: "Send to BIL-32 now" })).not.toBeInTheDocument());
});

it("says why nobody is told a message yet", () => {
  const base = { key: "SHA-9", id: "t", project_id: "p", title: "Count" };
  const message = (status: "failed" | "skipped", state: "held" | "dismissed"): ProjectMessage => ({
    id: "m", to_id: "b", text: "x", sent_at: 0, readers: [], on_its_way: [], state, from: { ...base, status },
  });
  expect(whatHappens(message("failed", "held"), "billing-api")).toBe(
    "SHA-9 is not done yet: it is failed. When it is done, the next task of billing-api that starts is told this.",
  );
  expect(whatHappens(message("skipped", "dismissed"), "billing-api")).toMatch(/^SHA-9 was skipped/);
});

it("shows the drops when the messages cannot be read", async () => {
  vi.spyOn(commands, "messageList").mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
  show();
  expect(await screen.findByText("Could not load the messages between projects")).toBeInTheDocument();
  expect(await screen.findByText("architecture-chat.txt")).toBeInTheDocument();
});
