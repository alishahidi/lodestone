import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { Toaster, toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type FoundLink, type ProjectLink } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { useLinkNotes } from "@/stores/links";
import { LinksScreen } from "./LinksScreen";
import { edgesOf, relation } from "./words";
import { choose } from "@/test/pick";

const WS = "ws0001";
const show = (ws = WS) => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[`/w/${ws}/links`]}>
        <main id="main" tabIndex={-1}>
          <Routes>
            <Route path="/w/:ws/links" element={<LinksScreen />} />
            <Route path="*" element={<p>Elsewhere</p>} />
          </Routes>
        </main>
      </MemoryRouter>
      <Toaster />
    </QueryClientProvider>,
  );
};
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const click = async (name: string | RegExp) => userEvent.click(await button(name));
const note = (title: string) => screen.findByLabelText(`Contract note: ${title}`);
const kept = () => commands.linkList(WS);

beforeEach(() => {
  installMockIpc();
  useLinkNotes.setState({ notes: {}, drafts: {} });
});
afterEach(() => {
  cleanup();
  toast.dismiss();
  vi.restoreAllMocks();
  clearMocks();
  window.history.replaceState(null, "", "/");
});

it("says in words what the map shows, for the project that is chosen", async () => {
  show();
  // The one with the most links is open first.
  expect(await button("billing-api, running, 4 links")).toHaveAttribute("aria-pressed", "true");
  const section = () => screen.getByRole("region", { name: /^(billing-api|web-app)$/ });
  const words = () => within(section()).getAllByRole("listitem").map((l) => l.textContent);
  await within(section()).findByText("1 does not fit");
  expect(words()).toEqual([
    "infra shares config with itdatabase and queue names",
    "shared-lib is a library it uses@acme/money",
    "web-app calls its APIInvoices REST v2",
    "mobile gets events from itinvoice.paid, invoice.voided1 does not fit",
  ]);
  await click(/^web-app, running/);
  expect(words()).toEqual(["shared-lib is a library it uses@acme/money", "billing-api is an API it callsInvoices REST v2"]);
  await click(/^billing-api is an API/);
  expect(await note("Invoices REST v2")).toHaveValue((await kept()).find((l) => l.kind === "api")?.note);
  const tasks = screen.getByRole("region", { name: "Tasks that touch it" });
  expect(within(tasks).getByText("BIL-32")).toBeVisible();
  expect(within(tasks).getByText("in progress")).toBeVisible();
});

it("keeps a note that is typed until it is saved, also when another project is opened", async () => {
  show();
  await click(/^web-app calls its API/);
  await userEvent.type(await note("Invoices REST v2"), " Dates are UTC.");
  expect(screen.getByText("not saved")).toBeVisible();
  await click(/^mobile, planning/);
  await click(/^web-app, running/);
  await click(/^billing-api is an API/);
  expect(await note("Invoices REST v2")).toHaveDisplayValue(/Dates are UTC\.$/);

  await click("Save note");
  await waitFor(() => expect(screen.queryByText("not saved")).toBeNull());
  expect(await note("Invoices REST v2")).toHaveFocus();
  const api = (await kept()).find((l) => l.kind === "api");
  expect(api?.note).toMatch(/Dates are UTC\.$/);
  expect(api?.tasks).toHaveLength(2);

  await userEvent.type(await note("Invoices REST v2"), "x");
  await click("Discard");
  expect(await note("Invoices REST v2")).toHaveValue(api?.note);
  expect(document.getElementById("main")).toHaveFocus();
});

it("keeps what was typed when a note is refused", async () => {
  show();
  const secret = `ghp_${"a1".repeat(12)}`;
  await click(/^web-app calls its API/);
  fireEvent.change(await note("Invoices REST v2"), { target: { value: secret } });
  await click("Save note");
  expect(await screen.findByRole("alert")).toHaveTextContent("looks like it holds a secret");
  expect(await note("Invoices REST v2")).toHaveValue(secret);
});

it("adds a link, shows it, changes it and deletes it", async () => {
  show();
  await click("Add link");
  const dialog = within(await screen.findByRole("dialog", { name: "Add a link" }));
  const pick = async (label: string, name: string) => choose(dialog.getByLabelText(label), name);
  await pick("Project", "docs-site");
  await pick("How it depends", "reads the configuration of");
  await pick("On which project", "docs-site");
  expect(dialog.getByRole("alert")).toHaveTextContent("cannot depend on itself");
  expect(dialog.getByRole("button", { name: "Add link" })).toBeDisabled();
  await pick("On which project", "infra");
  await userEvent.type(dialog.getByLabelText("What it is about"), "domains.yaml");
  await userEvent.click(dialog.getByRole("button", { name: "Add link" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(await button(/^infra shares config with it/)).toHaveAttribute("aria-pressed", "true");
  expect(await button("docs-site, completed, 1 link")).toHaveAttribute("aria-pressed", "true");

  await click("Change link");
  const title = await screen.findByLabelText("What it is about");
  await userEvent.clear(title);
  await userEvent.type(title, "hosts.yaml");
  await click("Save");
  expect(await note("hosts.yaml")).toBeVisible();
  expect((await kept()).at(-1)).toMatchObject({ title: "hosts.yaml", kind: "shared_config" });

  await click("Delete the link about hosts.yaml");
  await click("Delete the link about hosts.yaml: Delete it now");
  expect(await screen.findByText("No links yet.")).toBeVisible();
  expect(await kept()).toHaveLength(5);
  expect(document.getElementById("main")).toHaveFocus();
});

it("says why a link was not added, and keeps the form", async () => {
  show();
  await click("Add link");
  const dialog = within(await screen.findByRole("dialog"));
  await choose(dialog.getByLabelText("Project"), "web-app");
  await choose(dialog.getByLabelText("On which project"), "shared-lib");
  await userEvent.type(dialog.getByLabelText("What it is about"), "@Acme/Money");
  await userEvent.click(dialog.getByRole("button", { name: "Add link" }));
  expect(await dialog.findByRole("alert")).toHaveTextContent("already");
  expect(dialog.getByLabelText("What it is about")).toHaveValue("@Acme/Money");
});

it("leaves the tasks of a project behind that is not part of the link any more", async () => {
  show();
  await click(/^web-app calls its API/);
  await click("Change link");
  await choose(await screen.findByLabelText("Project"), "mobile");
  await click("Save");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect((await kept()).find((l) => l.kind === "api")?.tasks.map((t) => t.key)).toEqual(["BIL-32"]);
});

it("chooses the tasks that touch a link", async () => {
  show();
  await click(/^web-app calls its API/);
  await click("Choose tasks");
  const dialog = within(await screen.findByRole("dialog"));
  expect(await dialog.findByRole("checkbox", { name: /BIL-32/ })).toBeChecked();
  await userEvent.type(dialog.getByLabelText("Find a task"), "replay");
  expect(dialog.queryByRole("checkbox", { name: /BIL-32/ })).toBeNull();
  await userEvent.click(dialog.getByRole("checkbox", { name: /BIL-34/ }));
  await userEvent.click(dialog.getByRole("button", { name: "Save" }));
  // The one that the filter hid is still chosen.
  await waitFor(async () => expect((await kept()).find((l) => l.kind === "api")?.tasks.map((t) => t.key)).toEqual(["BIL-32", "BIL-34", "WEB-23"]));
  // Found and looked at in one step: the list is drawn again while the links are read.
  await waitFor(() => expect(screen.getByText("BIL-34")).toBeVisible());
});

it("suggests what was found, and makes a link only of what is kept", async () => {
  show();
  await click("Detect again");
  expect(await screen.findByText("2 links found. Nothing is a link before you keep it.")).toBeVisible();
  expect(await kept()).toHaveLength(5);
  // The second half of a double click, and a key that is held down, decide nothing.
  fireEvent.click(await button(/^Dismiss: mobile calls/), { detail: 2 });
  expect(fireEvent.keyDown(await button(/^Dismiss: mobile calls/), { key: "Enter", repeat: true })).toBe(false);
  expect(await commands.linkFound(WS)).toHaveLength(2);

  await click(/^Keep link: mobile calls/);
  expect(await button(/^mobile calls its API/)).toHaveAttribute("aria-pressed", "true");
  await waitFor(async () => expect(await button(/^Keep link: web-app reads/)).toHaveFocus());
  await click(/^Dismiss: web-app reads/);
  await waitFor(() => expect(screen.queryByRole("list", { name: "Links that were found" })).toBeNull());
  expect(document.getElementById("main")).toHaveFocus();
  await click("Detect again");
  expect(await screen.findByText("Nothing new was found.")).toBeVisible();
  expect(await kept()).toHaveLength(6);
});

it("names what was left out, and says when the look fails", async () => {
  const look = vi.spyOn(commands, "linkDetect").mockRejectedValueOnce({ code: "internal", message: "The projects could not be read.", details: null });
  show();
  await click("Detect again");
  expect(await screen.findByRole("alert")).toHaveTextContent("The projects could not be read.");
  look.mockResolvedValueOnce({ found: [], notes: ["The folder of infra could not be read."] });
  await click("Try again");
  await userEvent.click(await screen.findByText("1 note about what was left out"));
  expect(screen.getByText("The folder of infra could not be read.")).toBeVisible();
  expect(screen.queryByRole("alert")).toBeNull();
});

it("says what to do when there is nothing yet, or nothing can be read", async () => {
  show("ws0002");
  expect(await screen.findByText(/^No links yet\. Lodestone can look/)).toBeVisible();
  expect(screen.getByRole("button", { name: "Detect links" })).toBeVisible();
  cleanup();

  show("ws0003");
  expect(await screen.findByText(/^A link needs two projects/)).toBeVisible();
  expect(screen.queryByRole("button", { name: "Add link" })).toBeNull();
  cleanup();

  clearMocks();
  window.history.replaceState(null, "", "/?mock=error");
  installMockIpc();
  show();
  expect(await screen.findByRole("alert")).toHaveTextContent("Could not load links");
  expect(screen.getByRole("button", { name: "Try again" })).toBeVisible();
});

const link = (from_id: string, to_id: string, kind: ProjectLink["kind"]): ProjectLink => ({
  id: `${from_id}${to_id}${kind}`, from_id, to_id, kind, title: "x", note: "", tasks: [], created_at: 1,
});

it("draws one line for two projects, with an arrow to who is called or who gets something", () => {
  expect(edgesOf([link("a", "b", "library")], [])).toEqual([{ from: "a", to: "b", label: "library", isBroken: false, isFound: false, arrows: { from: false, to: true } }]);
  expect(edgesOf([link("a", "b", "api")], [])[0]).toMatchObject({ label: "calls API", arrows: { from: true, to: false } });
  const both = [link("a", "b", "api"), link("b", "a", "events"), link("a", "b", "events")];
  expect(edgesOf(both, [])).toEqual([{ from: "a", to: "b", label: "3 links", isBroken: false, isFound: false, arrows: { from: true, to: true } }]);
  // A suggestion changes no line that is there, and is marked when it is the only one.
  const found = { ...link("a", "b", "library"), why: "x" } as unknown as FoundLink;
  expect(edgesOf([link("a", "b", "events")], [found])[0]).toMatchObject({ label: "events", isFound: false });
  expect(edgesOf([], [found])[0]).toMatchObject({ label: "library?", isFound: true });
});

it("has words for both ends of every kind", () => {
  const kinds = ["library", "api", "events", "shared_config"] as const;
  const words = kinds.flatMap((kind) => ["a", "b"].map((id) => relation(link("a", "b", kind), id)));
  expect(new Set(words).size).toBe(8);
});

it("says what stands behind a link, looks at a new one by itself, and names every place that does not fit", async () => {
  show();
  const uses = async (title: string) => within(await screen.findByRole("list", { name: `Uses behind ${title}` }));
  // What does not fit is open first.
  const events = await uses("invoice.paid, invoice.voided");
  expect(events.getAllByRole("listitem").map((l) => l.textContent)).toEqual([expect.stringMatching(/^invoice\.voided.*does not fit.*Events\.kt:22/), expect.stringMatching(/^invoice\.paid.*fits/)]);
  expect(events.getAllByRole("button", { name: /^Fix it/ })).toHaveLength(1);
  const look = vi.spyOn(commands, "linkLook");
  await click(/^Keep link: mobile calls/);
  await waitFor(() => expect(look).toHaveBeenCalledTimes(1));
  expect(await screen.findByText(/^No use was seen in the files/)).toBeVisible();
  await click("Every use");
  const all = within(await screen.findByRole("list", { name: "Every use" })).getAllByRole("listitem");
  expect(all[0]).toHaveTextContent(/^does not fitinvoice\.voided/);
  expect(all.length).toBeGreaterThan(6);
});
