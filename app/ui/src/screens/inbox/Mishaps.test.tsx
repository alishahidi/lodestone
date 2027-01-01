// What went wrong in the review of the Inbox: slow answers, quick clicks and screens that are left too early.
import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, configure, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect } from "react";
import { MemoryRouter, Route, Routes, useNavigate } from "react-router";
import { Toaster, toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type OpenDrop } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { useInboxStore } from "@/stores/inbox";
import { ApplyDrop } from "./ApplyDrop";
import { InboxScreen } from "./InboxScreen";

const WS = "ws0001";
let go: (to: string) => void;
function Go() {
  const navigate = useNavigate();
  useEffect(() => {
    go = (to) => void navigate(to);
  }, [navigate]);
  return null;
}
let client: QueryClient;
const show = (route = `/w/${WS}/inbox`) => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[route]}>
        <Go />
        <main id="main" tabIndex={-1}>
          <Routes>
            <Route path="/w/:ws/inbox" element={<InboxScreen />} />
            <Route path="/w/:ws/inbox/:drop" element={<InboxScreen />} />
            <Route path="/w/:ws/inbox/:drop/apply" element={<ApplyDrop />} />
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
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const waiting = async () => (await commands.inboxList(WS)).find((e) => e.dropped.name === "architecture-chat.txt")!.dropped.id;
/** A command that answers only when it is told to. It asks the backend at once. */
function held<K extends keyof typeof commands>(name: K) {
  const real = commands[name] as (...a: unknown[]) => Promise<unknown>;
  let free = () => {};
  const gate = new Promise<void>((done) => (free = done));
  const spy = vi.spyOn(commands, name).mockImplementation((async (...a: unknown[]) => {
    const got = await real(...a);
    await gate;
    return got;
  }) as never);
  return { spy, free };
}

const slow = <K extends "inboxEdit" | "inboxAlign">(name: K, ms: number) => {
  const real = commands[name] as (...a: unknown[]) => Promise<unknown>;
  vi.spyOn(commands, name).mockImplementation((async (...a: unknown[]) => (await wait(ms), real(...a))) as never);
};

configure({ asyncUtilTimeout: 3000 });
beforeEach(() => {
  installMockIpc();
  toast.dismiss();
  useInboxStore.setState({ drafts: {}, edits: {}, runs: {}, open: null });
});
afterEach(async () => {
  cleanup();
  await wait(0);
  vi.restoreAllMocks();
  clearMocks();
});

it("'Accept all' does not accept the old words of a proposal that is being edited", async () => {
  const id = await waiting();
  show(`/w/${WS}/inbox/${id}`);
  await click(/Module borders/);
  await click("Edit");
  const field = await screen.findByLabelText("Content");
  await userEvent.clear(field);
  await userEvent.type(field, "My own words");
  await click("Accept all");
  await screen.findByText(/All reviewed|left to review/);
  await wait(200);
  const now = await commands.inboxOpen(id);
  const it = now.review.proposals.find((l) => l.proposal.draft.title === "Module borders")!.proposal;
  const text = it.draft.adds.adds === "item" && "text" in it.draft.adds.body ? it.draft.adds.body.text : "";
  expect({ state: it.state, text, stillTold: screen.queryByDisplayValue("My own words") !== null }).not.toEqual({
    state: "accepted", text: "Read invoices only through billing-api. Never open its database from here.", stillTold: false,
  });
});

it("what is typed while an edit is saved is not lost", async () => {
  const id = await waiting();
  show(`/w/${WS}/inbox/${id}`);
  await click(/Module borders/);
  await click("Edit");
  const field = await screen.findByLabelText("Content");
  const save = held("inboxEdit");
  await click("Save");
  await screen.findByRole("button", { name: "Saving" });
  await userEvent.type(field, " typed later");
  expect(field).toHaveValue("Read invoices only through billing-api. Never open its database from here. typed later");
  save.free();
  await waitFor(() => expect(screen.queryByRole("button", { name: "Saving" })).not.toBeInTheDocument());
  expect(document.body.textContent).toContain("typed later");
});

it("a slow answer does not take the user away from the proposal that they opened meanwhile", async () => {
  const { dropped } = await commands.inboxAlign(WS).then(async (e) => (await commands.inboxRead(e.dropped.id), e));
  show(`/w/${WS}/inbox/${dropped.id}`);
  await screen.findByRole("heading", { name: "How to write a commit, once" });
  const decide = held("inboxDecide");
  await click("Accept");
  await click(/Which tests verify runs/);
  expect(await screen.findByRole("heading", { name: "Which tests verify runs" })).toBeInTheDocument();
  decide.free();
  await screen.findByText("2 left to review");
  await wait(50);
  expect(screen.getByRole("heading", { name: "Which tests verify runs" })).toBeInTheDocument();
});

it("an older answer does not replace a newer one", async () => {
  const id = await waiting();
  show(`/w/${WS}/inbox/${id}`);
  await screen.findByText("3 left to review");
  go("/elsewhere");
  await screen.findByText("Elsewhere");
  const open = held("inboxOpen");
  go(`/w/${WS}/inbox/${id}`);
  await screen.findByText("3 left to review");
  await waitFor(() => expect(open.spy).toHaveBeenCalled());
  await wait(50);
  await click("Accept");
  await screen.findByText("2 left to review");
  open.free();
  await wait(100);
  expect(screen.getByText(/left to review/)).toHaveTextContent("2 left to review");
});

it("the plural of what does not fit is right", async () => {
  const id = await waiting();
  const real = await commands.inboxOpen(id);
  const bad: OpenDrop = { ...real, review: { ...real.review, proposals: real.review.proposals.map((l, i) => (i < 2 ? { ...l, problem: "No.", changes: [] } : l)) } };
  vi.spyOn(commands, "inboxOpen").mockResolvedValue(bad);
  vi.spyOn(commands, "inboxAcceptAll").mockResolvedValue({ ...bad, review: { ...bad.review, proposals: bad.review.proposals.slice(0, 2) } });
  show(`/w/${WS}/inbox/${id}`);
  await click("Accept all");
  expect(await screen.findByText(/^2 proposals do/)).toHaveTextContent("2 proposals do not fit your library.");
});

const applyScreen = async () => {
  const id = await waiting();
  await commands.inboxAcceptAll(id);
  show(`/w/${WS}/inbox/${id}/apply`);
  await waitFor(() => expect(screen.getByRole("checkbox", { name: "Write into docs-site" })).toBeChecked());
  return id;
};

it("when no project could be written, it does not say that the next session picks it up", async () => {
  await applyScreen();
  vi.spyOn(commands, "libraryApply").mockRejectedValue({ code: "io", message: "The disk is full.", details: null });
  await click("Write these files");
  await screen.findByRole("heading", { name: "3 proposals taken over" });
  expect((await screen.findAllByText("The disk is full.")).length).toBeGreaterThan(0);
  expect(screen.queryByText(/The next session in each of these projects picks up what changed/)).not.toBeInTheDocument();
});

it("a project that could not be written is told to somebody who left the screen", async () => {
  await applyScreen();
  const apply = held("inboxApply");
  vi.spyOn(commands, "libraryApply").mockRejectedValue({ code: "io", message: "The disk is full.", details: null });
  await click("Write these files");
  expect(await button("Write these files")).toHaveAttribute("aria-disabled", "true");
  go(`/w/${WS}/inbox`);
  await screen.findByLabelText("Or paste text");
  apply.free();
  await waitFor(() => expect(commands.libraryApply).toHaveBeenCalled());
  await waitFor(() => expect(document.body.textContent).toContain("The disk is full."), { timeout: 3000 });
});

it("a change that was refused is told to somebody who left the screen", async () => {
  await applyScreen();
  vi.spyOn(commands, "inboxApply").mockImplementation(async () => {
    await wait(300);
    throw { code: "invalid", message: "Something changed since you looked at this.", details: null };
  });
  await click("Write these files");
  expect(await button("Write these files")).toHaveAttribute("aria-disabled", "true");
  go(`/w/${WS}/inbox`);
  await screen.findByLabelText("Or paste text");
  await wait(700);
  expect(document.body.textContent).toContain("Something changed since you looked at this.");
});

it("the last page says when it cannot read the projects, so 'Undo' and what to commit are not missing without a word", async () => {
  await applyScreen();
  vi.spyOn(commands, "libraryProjects").mockRejectedValue({ code: "io", message: "The projects cannot be read.", details: null });
  await click("Write these files");
  await screen.findByRole("heading", { name: "3 proposals taken over" });
  await wait(200);
  expect(document.body.textContent).toContain("The projects cannot be read.");
});

it("the apply screen says when it could not load the proposals again", async () => {
  const id = await applyScreen();
  go(`/w/${WS}/inbox/${id}`);
  await button(/^Apply 3/);
  // A fetch that is still on its way would answer for the one that fails.
  await waitFor(() => expect(client.isFetching()).toBe(0));
  vi.spyOn(commands, "inboxOpen").mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
  go(`/w/${WS}/inbox/${id}/apply`);
  await screen.findByRole("heading", { name: /^Apply to/ });
  await wait(200);
  expect(document.body.textContent).toContain("The database is locked.");
});

it("after the library changed, a second click does not apply what nobody looked at", async () => {
  await applyScreen();
  const java = (await commands.libraryItems(WS)).find((i) => i.name === "Java style")!;
  if ("text" in java.body) await commands.libraryUpdate(java.id, 1, java.name, null, { ...java.body, text: `${java.body.text} Unseen words.` });
  await click("Write these files");
  await screen.findByRole("alert");
  await wait(300);
  await click(/Write these files|Take over/);
  await wait(300);
  expect(screen.queryByRole("heading", { name: "3 proposals taken over" })).not.toBeInTheDocument();
});

it("leaving while files are added does not leave a drop that nobody reads and the text that is still there", async () => {
  show();
  await userEvent.type(await screen.findByLabelText("Or paste text"), "Slow to add");
  const add = held("inboxAdd");
  const read = vi.spyOn(commands, "inboxRead");
  await click("Read and propose");
  await button("Adding");
  go("/elsewhere");
  await screen.findByText("Elsewhere");
  add.free();
  await wait(200);
  go(`/w/${WS}/inbox`);
  await screen.findByText("Slow to add", { selector: "span" }).catch(() => undefined);
  const kept = (await commands.inboxList(WS)).filter((e) => e.dropped.name === "Slow to add").length;
  const typed = (await screen.findByLabelText<HTMLTextAreaElement>("Or paste text")).value;
  expect({ kept, typed, read: read.mock.calls.length }).toEqual({ kept: 1, typed: "", read: 1 });
});

it("leaving and coming back while it is added does not add and read it twice", async () => {
  show();
  await userEvent.type(await screen.findByLabelText("Or paste text"), "Slow to add");
  const add = held("inboxAdd");
  await click("Read and propose");
  await button("Adding");
  go("/elsewhere");
  await screen.findByText("Elsewhere");
  go(`/w/${WS}/inbox`);
  await userEvent.click(await button(/Read and propose|Adding/));
  add.free();
  await wait(300);
  expect((await commands.inboxList(WS)).filter((e) => e.dropped.name === "Slow to add")).toHaveLength(1);
});

it("a decision that failed is told to somebody who opened another screen", async () => {
  const id = await waiting();
  show(`/w/${WS}/inbox/${id}`);
  vi.spyOn(commands, "inboxDecide").mockImplementation(async () => {
    await wait(200);
    throw { code: "storage", message: "The database is locked.", details: null };
  });
  await click("Accept");
  go(`/w/${WS}/inbox`);
  await screen.findByLabelText("Or paste text");
  await wait(500);
  expect(document.body.textContent).toContain("The database is locked.");
});

it("an edit that is saved cannot be cancelled any more, and says so", async () => {
  const id = await waiting();
  show(`/w/${WS}/inbox/${id}`);
  await click(/Module borders/);
  await click("Edit");
  const field = await screen.findByLabelText("Title");
  await userEvent.clear(field);
  await userEvent.type(field, "Better words");
  slow("inboxEdit", 200);
  await click("Save");
  // It is on its way, so "Cancel" would promise something that is not true.
  expect(await button("Saving")).toHaveAttribute("aria-disabled", "true");
  expect(await button("Cancel")).toHaveAttribute("aria-disabled", "true");
  await click("Cancel");
  expect(screen.getByLabelText("Title")).toHaveValue("Better words");
  await wait(500);
  expect((await commands.inboxOpen(id)).review.proposals.map((l) => l.proposal.draft.title)).toContain("Better words");
});

it("leaving right after 'Align everything' does not leave an entry that nobody reads, without a word", async () => {
  show(`/w/${WS}/inbox`);
  slow("inboxAlign", 200);
  const read = vi.spyOn(commands, "inboxRead");
  await click("Align everything");
  go("/elsewhere");
  await wait(500);
  const made = (await commands.inboxList(WS)).filter((e) => e.dropped.kind === "alignment").length;
  expect({ made, read: read.mock.calls.length }).toEqual({ made, read: made });
});

it("the last page does not promise items to projects when only a decision was taken over", async () => {
  const id = await waiting();
  const look = (await commands.inboxOpen(id)).review.proposals.find((l) => l.proposal.draft.adds.adds === "decision")!;
  await commands.inboxDecide(look.proposal.id, "accepted");
  show(`/w/${WS}/inbox/${id}/apply`);
  await screen.findByRole("checkbox", { name: "Write into docs-site" });
  await click("Take over, write no files");
  await screen.findByRole("heading", { name: "1 proposal taken over" });
  expect(document.body.textContent).not.toContain("Your projects get the new items when you apply the library");
});

it("two quick clicks on 'Write these files' apply once", async () => {
  const id = await waiting();
  await commands.inboxAcceptAll(id);
  const apply = vi.spyOn(commands, "inboxApply");
  show(`/w/${WS}/inbox/${id}/apply`);
  await screen.findByRole("checkbox", { name: "Write into docs-site" });
  await userEvent.dblClick(screen.getByRole("button", { name: "Write these files" }));
  await screen.findByRole("heading", { name: "3 proposals taken over" });
  expect(apply).toHaveBeenCalledOnce();
});

it("two quick clicks on 'Read and propose' and on 'Align everything' read once", async () => {
  show(`/w/${WS}/inbox`);
  const read = vi.spyOn(commands, "inboxRead");
  await userEvent.type(await screen.findByLabelText("Or paste text"), "Notes");
  await userEvent.dblClick(screen.getByRole("button", { name: "Read and propose" }));
  await screen.findByRole("heading", { name: "Reading Notes" });
  go(`/w/${WS}/inbox`);
  await waitFor(() => expect(screen.queryByRole("heading", { name: /Notes$/ })).not.toBeInTheDocument());
  await userEvent.dblClick(await screen.findByRole("button", { name: "Align everything" }));
  await screen.findByRole("heading", { name: "Reading your library" });
  expect(read).toHaveBeenCalledTimes(2);
});

it("a failed refetch of a drop is told, and the proposals stay", async () => {
  const id = await waiting();
  show(`/w/${WS}/inbox/${id}`);
  await screen.findByText("3 left to review");
  go("/elsewhere");
  await screen.findByText("Elsewhere");
  vi.spyOn(commands, "inboxOpen").mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
  go(`/w/${WS}/inbox/${id}`);
  expect(await screen.findByText(/The database is locked\. What you see can be old/)).toBeInTheDocument();
  expect(screen.getByText("3 left to review")).toBeInTheDocument();
});

it("what is typed for one workspace does not show in another one", async () => {
  show(`/w/${WS}/inbox`);
  await userEvent.type(await screen.findByLabelText("Or paste text"), "Only here");
  go("/w/ws0002/inbox");
  await wait(200);
  expect(await screen.findByLabelText("Or paste text")).toHaveValue("");
  go(`/w/${WS}/inbox`);
  await wait(200);
  expect(await screen.findByLabelText("Or paste text")).toHaveValue("Only here");
});

it("the second click of a double click decides nothing", async () => {
  const id = await waiting();
  const decide = vi.spyOn(commands, "inboxDecide");
  show(`/w/${WS}/inbox/${id}`);
  await screen.findByRole("heading", { name: "Module borders" });
  fireEvent.click(await button("Reject"), { detail: 2 });
  fireEvent.click(await button("Accept"), { detail: 2 });
  await wait(50);
  expect(decide).not.toHaveBeenCalled();
  fireEvent.click(await button("Accept"), { detail: 1 });
  await screen.findByText("2 left to review");
  expect(decide).toHaveBeenCalledOnce();
});

it("'Accept all' opens the proposal that is still being changed, and its row says so", async () => {
  const id = await waiting();
  const all = vi.spyOn(commands, "inboxAcceptAll");
  show(`/w/${WS}/inbox/${id}`);
  await click(/Module borders/);
  await click("Edit");
  await click(/Optional in Java/);
  await click("Accept all");
  expect(await screen.findByText(/You are still changing "Module borders"/)).toBeInTheDocument();
  expect(await screen.findByRole("form", { name: "Edit Module borders" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^being edited/ })).toHaveTextContent("Module borders");
  expect(all).not.toHaveBeenCalled();
});
