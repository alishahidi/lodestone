import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { Toaster, toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { useLinkNotes } from "@/stores/links";
import { LinksScreen } from "./LinksScreen";

const WS = "ws0001";
const show = () =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter initialEntries={[`/w/${WS}/links`]}>
        <main id="main" tabIndex={-1}>
          <Routes>
            <Route path="/w/:ws/links" element={<LinksScreen />} />
          </Routes>
        </main>
      </MemoryRouter>
      <Toaster />
    </QueryClientProvider>,
  );
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const click = async (name: string | RegExp) => userEvent.click(await button(name));
const note = () => screen.findByLabelText(/^Contract note:/);
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const api = async () => (await commands.linkList(WS)).find((l) => l.title === "Invoices REST v2");
/** Lets each save take a moment, as when the database is busy. */
const slowSaves = (ms: number) => {
  const real = commands.linkUpdate;
  vi.spyOn(commands, "linkUpdate").mockImplementation(async (id, draft) => {
    await wait(ms);
    return real(id, draft);
  });
};
/** The two lists come back one after the other, as two calls of the real backend do. */
const slowFound = (ms: number) => {
  const real = commands.linkFound;
  vi.spyOn(commands, "linkFound").mockImplementation(async (ws) => {
    await wait(ms);
    return real(ws);
  });
};

beforeEach(() => {
  installMockIpc();
  useLinkNotes.setState({ notes: {}, drafts: {} });
});
afterEach(() => {
  cleanup();
  toast.dismiss();
  vi.restoreAllMocks();
  clearMocks();
});

it("keeps a saved note when the tasks are chosen while the note is still being saved", async () => {
  show();
  await click(/^web-app calls its API/);
  slowSaves(400);
  fireEvent.change(await note(), { target: { value: "Dates are UTC." } });
  await click("Save note");
  await click("Choose tasks");
  const dialog = within(await screen.findByRole("dialog"));
  await userEvent.click(await dialog.findByRole("checkbox", { name: /BIL-34/ }));
  await userEvent.click(dialog.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull(), { timeout: 3000 });
  expect((await api())?.tasks.map((t) => t.key)).toContain("BIL-34");
  expect((await api())?.note).toBe("Dates are UTC.");
});

it("keeps a saved note when the link is changed in a dialog that was opened while the note was still being saved", async () => {
  show();
  await click(/^web-app calls its API/);
  slowSaves(150);
  fireEvent.change(await note(), { target: { value: "Dates are UTC." } });
  await click("Save note");
  await click("Change link");
  // The user takes a second to think. The note is long saved by then.
  await wait(500);
  expect((await api())?.note).toBe("Dates are UTC.");
  await userEvent.selectOptions(await screen.findByLabelText("How it depends"), "gets events from");
  await click("Save");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect((await api())?.note).toBe("Dates are UTC.");
});

it("says that a note was not saved, also when another project was opened meanwhile", async () => {
  show();
  await click(/^web-app calls its API/);
  vi.spyOn(commands, "linkUpdate").mockImplementation(async () => {
    await wait(200);
    throw { code: "storage", message: "Lodestone could not read its database.", details: null };
  });
  fireEvent.change(await note(), { target: { value: "Dates are UTC." } });
  await click("Save note");
  await click(/^docs-site, completed/);
  expect(await screen.findByText(/could not read its database/, {}, { timeout: 1500 })).toBeInTheDocument();
});

it("does not lose the keyboard when the only suggestion is dismissed and there is no link", async () => {
  for (const { id } of await commands.linkList(WS)) await commands.linkDelete(id);
  show();
  await click(/^Dismiss: mobile calls/);
  expect(await screen.findByText(/^No links yet\. Lodestone can look/)).toBeVisible();
  await wait(100);
  expect(document.body).not.toHaveFocus();
});

it("does not lose the keyboard when a link is deleted and the two lists are read one after the other", async () => {
  slowFound(60);
  show();
  await click(/^web-app calls its API/);
  await click("Delete the link about Invoices REST v2");
  await click("Delete the link about Invoices REST v2: Delete it now");
  await waitFor(() => expect(screen.queryByRole("button", { name: /^web-app calls its API/ })).toBeNull());
  await wait(200);
  expect(document.body).not.toHaveFocus();
});

it("shows the link that was changed when the two lists are read one after the other", async () => {
  slowFound(60);
  show();
  await click(/^web-app, running/);
  await click(/^billing-api is an API/);
  await click("Change link");
  await userEvent.selectOptions(await screen.findByLabelText("Project"), "mobile");
  await click("Save");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await wait(200);
  expect(await screen.findByLabelText("Contract note: Invoices REST v2")).toBeVisible();
});

it("does not lose the keyboard when the first link of a workspace is kept and the links are read last", async () => {
  for (const { id } of await commands.linkList(WS)) await commands.linkDelete(id);
  show();
  const keep = await button(/^Keep link: mobile calls/);
  const real = commands.linkList;
  vi.spyOn(commands, "linkList").mockImplementation(async (ws) => {
    await wait(60);
    return real(ws);
  });
  await userEvent.click(keep);
  expect(await button(/calls its API|is an API it calls/)).toBeVisible();
  await wait(100);
  expect(document.body).not.toHaveFocus();
});

it("keeps a note that was typed for a new link when Esc closes the dialog", async () => {
  show();
  await click("Add link");
  await userEvent.type(await screen.findByLabelText("Contract note (optional)"), "Dates are UTC.");
  await userEvent.keyboard("{Escape}");
  // Still open and asking, or opened again with the text: both lose nothing.
  if (!screen.queryByRole("dialog")) await click("Add link");
  expect(await screen.findByLabelText("Contract note (optional)")).toHaveValue("Dates are UTC.");
});

it("starts a new link with the project that is shown beside the map", async () => {
  // shared-lib has the most links now, so it is the one that is open.
  for (const l of await commands.linkList(WS)) if (l.title !== "@acme/money") await commands.linkDelete(l.id);
  show();
  expect(await button("shared-lib, running, 2 links")).toHaveAttribute("aria-pressed", "true");
  await click("Add link");
  const project = await screen.findByLabelText<HTMLSelectElement>("Project");
  expect(project.selectedOptions[0]?.text).toBe("shared-lib");
});

it("forgets a new link when the user cancels it", async () => {
  show();
  await click("Add link");
  await userEvent.type(await screen.findByLabelText("Contract note (optional)"), "Dates are UTC.");
  await click("Cancel");
  await click("Add link");
  expect(await screen.findByLabelText("Contract note (optional)")).toHaveValue("");
});

it("keeps what is typed while a note is saved", async () => {
  show();
  await click(/^web-app calls its API/);
  slowSaves(150);
  fireEvent.change(await note(), { target: { value: "Dates are UTC." } });
  await click("Save note");
  fireEvent.change(await note(), { target: { value: "Dates are UTC. Amounts are whole." } });
  await waitFor(async () => expect((await api())?.note).toBe("Dates are UTC."));
  await wait(100);
  expect(await note()).toHaveValue("Dates are UTC. Amounts are whole.");
  expect(screen.getByText("not saved")).toBeVisible();
});
