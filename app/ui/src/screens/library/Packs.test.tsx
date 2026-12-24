import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { configure, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { Toaster } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { LibraryScreen } from "./LibraryScreen";
import { itemText } from "./itemText";
import { countsOf } from "./kinds";

const show = (route: string | { pathname: string; state: object } = "/w/ws0001/library/packs") =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter initialEntries={[route]}>
        <Routes>
          <Route path="/w/:ws/library/:tab?" element={<LibraryScreen />} />
        </Routes>
      </MemoryRouter>
      <Toaster />
    </QueryClientProvider>,
  );
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const named = async (name: string) => (await commands.libraryItems("ws0001")).find((i) => i.name === name);
const look = async (typed: string) => {
  const field = await screen.findByLabelText("Folder or git URL");
  await userEvent.clear(field);
  await userEvent.type(field, typed);
  await userEvent.click(await button("Preview pack"));
};

configure({ asyncUtilTimeout: 4000 });
beforeEach(() => installMockIpc());
afterEach(() => {
  vi.restoreAllMocks();
  clearMocks();
});

it("shows each item of a folder before anything is taken", async () => {
  show();
  await look("/home/you/old-setup");
  expect(await screen.findByRole("heading", { name: "old-setup" })).toHaveFocus();
  // What is new is chosen. What would replace something, and documents, are not.
  expect(screen.getByRole("checkbox", { name: "Take Error messages" })).toBeChecked();
  expect(screen.getByRole("checkbox", { name: "Take Tests" })).not.toBeChecked();
  expect(screen.getByRole("checkbox", { name: "Take Glossary" })).not.toBeChecked();
  expect(screen.getByRole("checkbox", { name: "Take Deploy" })).toBeDisabled();
  expect(screen.getByText(/These settings stay where they are: permissions/)).toBeInTheDocument();

  await userEvent.click(await button(/^Deploy/));
  expect(screen.getByText(/holds a secret/)).toBeInTheDocument();
  expect(document.body.textContent).not.toMatch(/sk-ant/);
  await userEvent.click(await button(/^Format/));
  const hook = screen.getByRole("region", { name: "Format" });
  expect(hook).toHaveTextContent(/starts a program on this computer/);
  expect(hook).toHaveTextContent(/make format/);
  await userEvent.click(await button(/^Tests/));
  expect(screen.getByRole("region", { name: "Changes in Tests" })).toHaveTextContent(/\+.*Mock only what you do not own/);

  expect(await named("Error messages")).toBeUndefined();
  await userEvent.click(screen.getByRole("checkbox", { name: "Take Format" }));
  await userEvent.click(await button("Add 3 items"));
  expect(await screen.findByText(/^1 rule, 1 file of instructions, 1 MCP server from old-setup/)).toBeInTheDocument();
  expect(await named("Error messages")).toBeDefined();
  expect(await named("Format")).toBeUndefined();
  expect(await screen.findByText("1 rule, 1 file of instructions, 1 MCP server, from a local folder")).toBeInTheDocument();
});

it("does not choose a program from another computer", async () => {
  show();
  await look("https://git.example.com/team/pack.git");
  expect(await screen.findByRole("checkbox", { name: "Take Format" })).not.toBeChecked();
  // An address does not start anything here.
  expect(screen.getByRole("checkbox", { name: "Take tickets" })).toBeChecked();
  await userEvent.click(await button("Choose none"));
  expect(await button("Nothing chosen")).toHaveAttribute("aria-disabled", "true");
  await userEvent.click(await button("Back"));
  // What was typed is still there.
  expect(await screen.findByLabelText("Folder or git URL")).toHaveValue("https://git.example.com/team/pack.git");
});

it("updates a source, and removes it but for what the user changed", async () => {
  show();
  await userEvent.click(await button("Update accessible-ui"));
  expect(await screen.findByRole("region", { name: "Changes in React components" })).toHaveTextContent(/Every image has a text/);
  expect(await screen.findByText("newer than yours")).toBeInTheDocument();
  await userEvent.click(await button("Add 2 items"));
  await waitFor(async () => expect((await named("React components"))?.version).toBe(2));
  await userEvent.click(await button("Update accessible-ui"));
  expect(await screen.findByText(/has everything from here/)).toBeInTheDocument();
  await userEvent.click(await button("Back"));

  const focus = await named("Focus");
  if (focus) await commands.libraryUpdate(focus.id, 1, "Focus", null, { kind: "rule", paths: [], priority: 1, text: "Mine." });
  await userEvent.click(await button("Remove accessible-ui"));
  const dialog = await screen.findByRole("dialog");
  await userEvent.type(within(dialog).getByRole("textbox"), "accessible-ui");
  await userEvent.click(within(dialog).getByRole("button", { name: "Delete its items" }));
  expect(await screen.findByText(/What is yours stays: Focus/)).toBeInTheDocument();
  expect(await named("React components")).toBeUndefined();
});

it("takes the skills of Lodestone, and an item says where it is from", async () => {
  show();
  await userEvent.click(await button("Look at the skills of Lodestone"));
  // The library has another skill of this name.
  expect(await screen.findByRole("checkbox", { name: "Take a11y-review" })).not.toBeChecked();
  await userEvent.click(await button("Add 4 items"));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Look at the skills of Lodestone" })).not.toBeInTheDocument());
  const made = await named("find-the-cause");
  document.body.innerHTML = "";
  show(`/w/ws0001/library?item=${made?.id}`);
  expect(await screen.findByText(/Source: Skills of Lodestone/)).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Check for updates" })).toHaveAttribute("href", "/w/ws0001/library/packs");
});

it("says what is wrong, and lets the user try again", async () => {
  show();
  await look("old-setup");
  expect(await screen.findByRole("alert")).toHaveTextContent(/whole path of a folder/);
  await look("https://git.example.com/nowhere.git");
  expect(await screen.findByRole("alert")).toHaveTextContent(/Git could not copy/);
  await look("/home/you/empty");
  expect(await screen.findByText(/nothing here that the library can use/)).toBeInTheDocument();
  await userEvent.click(await button("Back"));

  await look("/home/you/old-setup");
  await screen.findByRole("heading", { name: "old-setup" });
  // Somebody changes the library while the user looks.
  await commands.libraryCreate("ws0001", null, "Error messages", null, { kind: "rule", paths: [], priority: 1, text: "Mine." });
  await userEvent.click(await button(/^Add/));
  expect(await screen.findByRole("alert")).toHaveTextContent(/changed in the meantime/);
  await userEvent.click(await button("Look again"));
  await waitFor(() => expect(screen.getByRole("checkbox", { name: "Take Error messages" })).not.toBeChecked());
});

it("exports a pack only without what is private", async () => {
  const wrote = vi.spyOn(commands, "libraryPackExport");
  show();
  expect(await screen.findByText("Export blocked: 2 private values found")).toBeInTheDocument();
  expect(screen.getByText("Invoices: text, line 3")).toBeInTheDocument();
  const run = await button("Choose a folder and export");
  expect(run).toHaveAttribute("aria-disabled", "true");
  await userEvent.click(run);
  expect(wrote).not.toHaveBeenCalled();
  expect(screen.getByRole("checkbox", { name: "2 documents" })).not.toBeChecked();
  // Without these two kinds nothing private is left.
  await userEvent.click(screen.getByRole("checkbox", { name: "1 file of requests" }));
  await userEvent.click(screen.getByRole("checkbox", { name: "2 MCP servers" }));
  await waitFor(() => expect(screen.queryByText(/Export blocked/)).not.toBeInTheDocument());
  await userEvent.click(screen.getByRole("checkbox", { name: "1 file of requests" }));
  await userEvent.click(await button("Replace it with placeholders"));
  expect(screen.getByText(/1 private value will be a placeholder/)).toBeInTheDocument();

  // More can be private now, so it asks again.
  await userEvent.click(screen.getByRole("checkbox", { name: "2 MCP servers" }));
  await userEvent.click(await button("Replace all 2 with placeholders"));

  const name = screen.getByLabelText("Pack name");
  expect(name).toHaveValue("Acme Platform library");
  await userEvent.clear(name);
  await userEvent.type(name, "Basics");
  await userEvent.click(await button("Choose a folder and export"));
  expect(await screen.findByText("/home/you/code/new-project/basics")).toBeInTheDocument();
  expect(wrote.mock.lastCall?.slice(4)).toEqual([true, false]);
  await userEvent.click(await button("Choose a folder and export"));
  expect(await screen.findByRole("alert")).toHaveTextContent(/a pack already .* copies are kept/);
  await userEvent.click(await button("Replace it"));
  expect(await screen.findByText("Pack written")).toBeInTheDocument();
  expect(wrote.mock.lastCall?.slice(4)).toEqual([true, true]);
});

it("writes an item as one text, with its files", () => {
  const text = itemText({
    kind: "hook", event: "Stop", matcher: "", command: "x.sh", timeout_secs: null, status_message: "", known_failures: "",
    files: [{ path: "x.sh", text: "make\n", executable: true }],
  });
  expect(text).toBe("Runs at: Stop\nFor: everything\nCommand: x.sh\n\n=== x.sh (a program) ===\nmake");
  expect(countsOf(["rule", "hook", "rule", "mcp_server", "mcp_server"])).toBe("2 rules, 1 hook, 2 MCP servers");
});

it("looks at a folder that was dropped into the Inbox, once", async () => {
  const look = vi.spyOn(commands, "libraryLookAt");
  show({ pathname: "/w/ws0001/library/packs", state: { address: "/home/you/old-setup" } });
  expect(await screen.findByRole("heading", { name: "old-setup" })).toBeInTheDocument();
  expect(look).toHaveBeenCalledOnce();
  await userEvent.click(await button("Back"));
  expect(await screen.findByLabelText("Folder or git URL")).toHaveValue("/home/you/old-setup");
  expect(look).toHaveBeenCalledOnce();
});
