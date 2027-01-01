import { clearMocks } from "@tauri-apps/api/mocks";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Toaster } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { useBin } from "@/stores/bin";
import { usePlanning } from "@/stores/planning";
import { renderWithProviders } from "@/test/render";
import { WorkScreen } from "./WorkScreen";

const WS = "ws0001";
const show = () => renderWithProviders(<><main id="main" tabIndex={-1}><WorkScreen /></main><Toaster /></>, { route: `/w/${WS}/requests`, path: "/w/:ws/requests" });
const click = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const talk = async (words: string) => {
  await commands.projectTrust("pr0004");
  return (await commands.walkTalk("pr0004", words, { thread: null, after: null })).walk.id;
};

beforeEach(() => {
  installMockIpc();
  usePlanning.setState({ texts: {} });
  useBin.setState({ drafts: [] });
});
afterEach(() => {
  vi.restoreAllMocks();
  clearMocks();
});

it("has talks, tasks, documents and words that were never sent, and finds each by any word", async () => {
  usePlanning.setState({ texts: { [`home-${WS}`]: "Half of an idea" } });
  await talk("Is a queue better here?");
  show();
  const all = await screen.findByRole("list", { name: "All" });
  expect(await within(all).findByRole("link", { name: /Is a queue better here\?.*Talk · billing-api/ })).toBeVisible();
  expect(await within(all).findByRole("link", { name: /BIL-32.*Task · billing-api/ })).toHaveAttribute("href", expect.stringContaining("/board?task="));
  expect(within(all).getByRole("link", { name: /Half of an idea.*Not sent · First page/ })).toHaveAttribute("href", `/w/${WS}`);
  const find = screen.getByRole("searchbox", { name: "Find in your work" });
  await userEvent.type(find, "queue better");
  await waitFor(() => expect(within(screen.getByRole("list", { name: "All" })).getAllByRole("listitem")).toHaveLength(1));
  await userEvent.clear(find);
  await userEvent.type(find, "zebra");
  expect(await screen.findByText('Nothing has "zebra".')).toBeVisible();
  await userEvent.clear(find);
  await click("Not sent");
  expect(within(await screen.findByRole("list", { name: "Not sent" })).getAllByRole("listitem")).toHaveLength(1);
});

it("puts a talk and unsent words into the bin, and gives both back", async () => {
  usePlanning.setState({ texts: { [`home-${WS}`]: "Half of an idea" } });
  await talk("Is a queue better here?");
  show();
  await click("Put into the bin: Is a queue better here?");
  await click("Put into the bin: Half of an idea");
  await waitFor(() => expect(usePlanning.getState().texts[`home-${WS}`]).toBe(""));
  await waitFor(async () => expect(await commands.walkRecent(WS)).toHaveLength(0));
  // Something else was written there meanwhile, and stays.
  usePlanning.getState().setText(`home-${WS}`, "Newer words");
  await click("Bin");
  const bin = await screen.findByRole("list", { name: "Bin" });
  await waitFor(() => expect(within(bin).getAllByRole("listitem")).toHaveLength(2));
  await click("Put back Half of an idea");
  expect(usePlanning.getState().texts[`home-${WS}`]).toBe("Newer words\n\nHalf of an idea");
  await click("Put back Is a queue better here?");
  expect(await screen.findByText(/^The bin is empty/)).toBeVisible();
  expect(await commands.walkRecent(WS)).toHaveLength(1);
});

it("says what failed, and shows the rest", async () => {
  vi.spyOn(commands, "walkRecent").mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
  show();
  expect(await screen.findByText(/The database is locked/)).toBeVisible();
  expect(await screen.findByRole("link", { name: /BIL-32/ })).toBeVisible();
});

it("keeps the unsent words of a talk that is deleted for good, and gives them back where they are seen", async () => {
  const id = await talk("Is a queue better here?");
  usePlanning.setState({ texts: { [`talk-${id}`]: "And with retries?" } });
  await commands.walkBin(id);
  show();
  await click("Bin");
  await click("Delete Is a queue better here?");
  await click("Delete Is a queue better here?: Delete it now");
  await waitFor(() => expect(useBin.getState().drafts.map((d) => d.text)).toEqual(["And with retries?"]));
  await click("Put back And with retries?");
  // The talk is gone, so its box is too.
  expect(usePlanning.getState().texts[`home-${WS}`]).toBe("And with retries?");
  expect(await screen.findByText(/^Its place is not here any more/)).toBeVisible();
});
