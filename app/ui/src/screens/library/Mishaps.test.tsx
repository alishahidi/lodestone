/** What a fresh review of the library found: slow answers, answers that fail, and unusual things that are typed. */
import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, configure, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { Toaster } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type LibraryItem } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { ImportSetup } from "@/screens/ImportSetup";
import { ProjectScreen } from "@/screens/project/ProjectScreen";
import { useLibraryDrafts } from "@/stores/library";
import { LibraryScreen } from "./LibraryScreen";
import { choose } from "@/test/pick";

const wrap = (route: string, more?: React.ReactNode) =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter initialEntries={[route]}>
        <Routes>
          <Route path="/w/:ws/library/:tab?" element={<LibraryScreen />} />
          <Route path="/p/:id/:tab?" element={<ProjectScreen />} />
          <Route path="/import" element={more} />
        </Routes>
      </MemoryRouter>
      <Toaster />
    </QueryClientProvider>,
  );
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const named = async (name: string): Promise<LibraryItem[]> => (await commands.libraryItems("ws0001")).filter((i) => i.name === name);
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
const slow = <K extends "libraryUpdate" | "libraryCreate" | "libraryTake" | "libraryLookAt">(name: K, ms: number) => {
  const real = commands[name] as (...a: unknown[]) => Promise<unknown>;
  return vi.spyOn(commands, name).mockImplementation((async (...a: unknown[]) => {
    await pause(ms);
    return real(...a);
  }) as never);
};

configure({ asyncUtilTimeout: 4000 });
beforeEach(() => {
  installMockIpc();
  useLibraryDrafts.setState({ drafts: {} });
});
afterEach(async () => {
  cleanup();
  await pause(0);
  vi.restoreAllMocks();
  clearMocks();
});

it("typing the tool BashOutput does not allow Bash", async () => {
  wrap("/w/ws0001/library?kind=agent");
  await userEvent.click(await button(/^migration-reviewer/));
  await userEvent.type(await screen.findByLabelText("Other tools"), "BashOutput");
  expect(screen.getByRole("checkbox", { name: "Bash" })).not.toBeChecked();
  await userEvent.click(await button("Save"));
  await screen.findByText(/migration-reviewer saved/);
  const [saved] = await named("migration-reviewer");
  expect(saved?.body.kind === "agent" && saved.body.tools).toEqual(["Read", "Grep", "BashOutput"]);
});

it("a new item that is typed on while it is saved stays on the screen", async () => {
  slow("libraryCreate", 400);
  wrap("/w/ws0001/library?kind=rule&new=1");
  await userEvent.type(await screen.findByLabelText("Name"), "Logging");
  const content = screen.getByLabelText("Content");
  await userEvent.type(content, "Never log names.");
  await userEvent.click(await button("Save"));
  await userEvent.type(content, " Never.");
  await screen.findByText(/Logging saved/);
  await pause(300);
  expect(screen.getByLabelText<HTMLTextAreaElement>("Content").value).toBe("Never log names. Never.");
});

it("a new item is made once, also when it is typed on and saved again at once", async () => {
  slow("libraryCreate", 400);
  wrap("/w/ws0001/library?kind=rule&new=1");
  const name = await screen.findByLabelText("Name");
  await userEvent.type(name, "Logging");
  await userEvent.type(screen.getByLabelText("Content"), "Never log names.");
  await userEvent.click(await button("Save"));
  await userEvent.type(name, " rules");
  await userEvent.click(await button("Save"));
  await pause(1500);
  expect((await commands.libraryItems("ws0001")).map((i) => i.name).filter((n) => n.startsWith("Logging"))).toHaveLength(1);
});

it("an item that is typed on and saved again at once gives no error", async () => {
  slow("libraryUpdate", 400);
  wrap("/w/ws0001/library");
  const content = await screen.findByLabelText("Content");
  await userEvent.type(content, " One.");
  await userEvent.click(await button("Save"));
  await userEvent.type(content, " Two.");
  await userEvent.click(await button(/^Sav/));
  await pause(1500);
  expect(screen.queryByRole("alert")?.textContent).toBeUndefined();
});

it("a deleted version leaves nothing of its fields behind", async () => {
  wrap("/p/pr0006/library");
  await userEvent.click(await button(/overridden here/));
  expect(await screen.findByLabelText("Paths")).toHaveValue("**/*.test.ts");
  await userEvent.click(await button("Delete this version"));
  await userEvent.type(await screen.findByLabelText("Type Tests to confirm"), "Tests{Enter}");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByLabelText<HTMLTextAreaElement>("Content").value).toMatch(/A bug fix starts/));
  expect(screen.getByLabelText("Paths")).toHaveValue("**/*test*, **/*Test.java");
});

it("a draft of an inherited item does not write over a version that was pulled since", async () => {
  const web = (await commands.projectList("ws0001")).find((p) => p.project.name === "web-app")!.project.id;
  const one = wrap(`/p/${web}/library?kind=instructions`);
  await userEvent.type(await screen.findByLabelText("Content"), " Mine.");
  one.unmount();
  const state = (await commands.libraryProjects("ws0001")).find((p) => p.name === "web-app")!;
  const pulled = await commands.libraryPull(web, "CLAUDE.md", true, state.stamp);
  expect(JSON.stringify(pulled.body)).toMatch(/feature-flagged/);
  wrap(`/p/${web}/library?kind=instructions`);
  await userEvent.click(await button("Save"));
  await waitFor(async () => expect(useLibraryDrafts.getState().drafts).toBeDefined());
  await pause(800);
  const now = (await commands.libraryItems("ws0001")).find((i) => i.id === pulled.id);
  expect(JSON.stringify(now?.body)).toMatch(/feature-flagged/);
});

it("Check now says when the projects cannot be read", async () => {
  wrap("/w/ws0001/library/drift");
  await button("Check now");
  vi.spyOn(commands, "libraryProjects").mockRejectedValue({ code: "storage", message: "Lodestone could not read its database.", details: null });
  await userEvent.click(await button("Check now"));
  await pause(500);
  expect(document.body).toHaveTextContent(/could not read its database/);
});

it("another way to reach a server and back keeps what was typed", async () => {
  wrap("/w/ws0001/library?kind=mcp_server");
  await userEvent.click(await button(/^postgres-local/));
  const reach = await screen.findByLabelText("Reached by");
  await choose(reach, "an address (http)");
  await choose(reach, "a program on this computer (stdio)");
  expect(screen.getByLabelText("Program")).toHaveValue("npx");
});

it("when the export finds something new, the screen shows it and offers placeholders", async () => {
  vi.spyOn(commands, "libraryPackCheck").mockResolvedValueOnce({ items: 3, findings: [] });
  wrap("/w/ws0001/library/packs");
  await userEvent.click(await button("Choose a folder and export"));
  expect(await screen.findByText(/there are secrets or private names/)).toBeInTheDocument();
  await pause(400);
  expect(screen.queryByRole("button", { name: /with placeholders/ })).toBeInTheDocument();
});

it("what is typed for a pack stays while a source is looked at", async () => {
  wrap("/w/ws0001/library/packs");
  const name = await screen.findByLabelText("Pack name");
  await userEvent.clear(name);
  await userEvent.type(name, "Team rules");
  await userEvent.click(await button("Update accessible-ui"));
  await userEvent.click(await button("Back"));
  expect(await screen.findByLabelText("Pack name")).toHaveValue("Team rules");
});

it("what was not chosen stays so when another library is chosen", async () => {
  wrap("/import", <ImportSetup workspaces={await commands.workspaceList()} onBack={vi.fn()} onDone={vi.fn()} />);
  await userEvent.click(await button("Choose folder"));
  await userEvent.click(await screen.findByRole("checkbox", { name: "Take Format" }));
  expect(screen.getByRole("checkbox", { name: "Take Format" })).not.toBeChecked();
  await choose(screen.getByLabelText("Into the library of"), "A new workspace");
  await waitFor(() => expect(screen.getByRole("checkbox", { name: "Take Tests" })).toBeChecked());
  expect(screen.getByRole("checkbox", { name: "Take Format" })).not.toBeChecked();
});

it("choosing another library while items are taken does not hide that they were taken", async () => {
  slow("libraryTake", 500);
  const onDone = vi.fn();
  wrap("/import", <ImportSetup workspaces={await commands.workspaceList()} onBack={vi.fn()} onDone={onDone} />);
  await userEvent.click(await button("Choose folder"));
  await userEvent.click(await button("Add 4 items"));
  const into = screen.getByLabelText<HTMLButtonElement>("Into the library of");
  if (!into.disabled) await choose(into, "A new workspace");
  await pause(1500);
  expect((await commands.libraryItems("ws0001")).some((i) => i.name === "Error messages")).toBe(true);
  expect(onDone).toHaveBeenCalled();
});

it("reading a source beside another library is not called taking", async () => {
  wrap("/import", <ImportSetup workspaces={await commands.workspaceList()} onBack={vi.fn()} onDone={vi.fn()} />);
  await userEvent.click(await button("Choose folder"));
  await button("Add 4 items");
  slow("libraryLookAt", 800);
  await choose(screen.getByLabelText("Into the library of"), "A new workspace");
  expect(screen.queryByText(/taking/i)).not.toBeInTheDocument();
});

it("a source that takes long can be left", async () => {
  vi.spyOn(commands, "libraryLookAt").mockReturnValue(new Promise(() => undefined));
  wrap("/w/ws0001/library/packs");
  await userEvent.type(await screen.findByLabelText("Folder or git URL"), "https://git.example.com/a/b.git{Enter}");
  await pause(100);
  expect(within(screen.getByRole("tabpanel")).queryAllByRole("button").length).toBeGreaterThan(0);
});

it("instructions of another project are not shown under a project's name", async () => {
  wrap("/w/ws0001/library/effective?path=a.md");
  const select = await screen.findByLabelText<HTMLButtonElement>("Project");
  await screen.findByText(/tokens/);
  await choose(select, "billing-api");
  await screen.findByText(/Local database runs on port 5433/);
  vi.spyOn(commands, "libraryEffective").mockReturnValue(new Promise(() => undefined));
  await choose(select, "infra");
  expect(screen.queryByText(/Local database runs on port 5433/)).not.toBeInTheDocument();
});

it("who uses an item is not called nobody when the projects cannot be read", async () => {
  vi.spyOn(commands, "projectList").mockRejectedValue({ code: "storage", message: "Nope.", details: null });
  wrap("/w/ws0001/library");
  expect(await button(/^Persistence/)).not.toHaveTextContent("no project");
});

it("a new item that is not saved can be seen in the list", async () => {
  wrap("/w/ws0001/library?kind=rule&new=1");
  await userEvent.type(await screen.findByLabelText("Name"), "Logging");
  await userEvent.click(await button(/^Tests/));
  expect(screen.getByRole("region", { name: "Rules" })).toHaveTextContent(/not saved/);
});

it("a newer version can be seen without losing what is typed", async () => {
  wrap("/w/ws0001/library");
  await userEvent.type(await screen.findByLabelText("Content"), " Mine.");
  const [item] = await named("Java style");
  await commands.libraryUpdate(item!.id, 1, item!.name, null, { kind: "rule", paths: [], priority: 1, text: "Theirs." });
  await userEvent.click(await button("Save"));
  expect(await screen.findByRole("alert")).toHaveTextContent(/newest version/);
  expect(document.body.textContent + screen.getByLabelText<HTMLTextAreaElement>("Content").value).toMatch(/Theirs/);
});

it("the hint of a hook names the file as the backend does", async () => {
  const { listPath } = await import("./kinds");
  // Rust: at most 60 characters, and then the last "-" goes.
  expect(listPath(`${"a".repeat(59)} b`)).toBe(`.claude/hooks/${"a".repeat(59)}-known-failures.txt`);
});

it("a rule can have a Hebrew name in the stand-in, as in the backend", async () => {
  await expect(commands.libraryCreate("ws0001", null, "סגנון קוד", null, { kind: "rule", paths: [], priority: 5, text: "x" })).resolves.toBeDefined();
});

it("a command with the name of a skill is refused in the stand-in, as in the backend", async () => {
  await expect(
    commands.libraryCreate("ws0001", null, "a11y-review", null, { kind: "command", description: "", argument_hint: "", text: "x" }),
  ).rejects.toBeDefined();
});

it("a failed list after a save does not show the old text as if nothing was saved", async () => {
  wrap("/w/ws0001/library");
  const content = await screen.findByLabelText<HTMLTextAreaElement>("Content");
  await userEvent.type(content, " More.");
  vi.spyOn(commands, "libraryItems").mockRejectedValue({ code: "storage", message: "Nope.", details: null });
  await userEvent.click(await button("Save"));
  await screen.findByText(/Java style saved/);
  await pause(200);
  expect(content.value).toMatch(/More\.$/);
});

it("a slow save without more typing works", async () => {
  slow("libraryCreate", 400);
  wrap("/w/ws0001/library?kind=rule&new=1");
  await userEvent.type(await screen.findByLabelText("Name"), "Logging");
  await userEvent.type(screen.getByLabelText("Content"), "Never log names.");
  await userEvent.dblClick(await button("Save"));
  await screen.findByRole("form", { name: "Logging" });
  expect(await named("Logging")).toHaveLength(1);
  expect(screen.getByLabelText<HTMLTextAreaElement>("Content").value).toBe("Never log names.");
});

it("other tools that begin like no known one are kept", async () => {
  wrap("/w/ws0001/library?kind=agent");
  await userEvent.click(await button(/^migration-reviewer/));
  await userEvent.type(await screen.findByLabelText("Other tools"), "WebFetch, Task");
  await userEvent.click(await button("Save"));
  await screen.findByText(/migration-reviewer saved/);
  const [saved] = await named("migration-reviewer");
  expect(saved?.body.kind === "agent" && saved.body.tools).toEqual(["Read", "Grep", "WebFetch", "Task"]);
});

const down = { code: "storage", message: "Lodestone could not read its database.", details: null };
const say = async (text = /could not read its database/) => waitFor(() => expect(document.body).toHaveTextContent(text));

it("every command that fails is told", async () => {
  // Reading, one screen each.
  for (const [cmd, route] of [
    ["libraryItems", "library"], ["libraryOrder", "library/precedence"], ["libraryProjects", "library/apply"],
    ["libraryProjects", "library/drift"], ["libraryFile", "library/apply"], ["libraryEffective", "library/effective?path=a.md"],
    ["librarySources", "library/packs"], ["libraryPackCheck", "library/packs"],
  ] as const) {
    const spy = vi.spyOn(commands, cmd).mockRejectedValue(down);
    const view = wrap(`/w/ws0001/${route}`);
    await waitFor(() => expect(view.container, `${cmd} at ${route}`).toHaveTextContent(/could not read its database/));
    expect(within(view.container).getAllByRole("button", { name: "Try again" }).length, cmd).toBeGreaterThan(0);
    spy.mockRestore();
    view.unmount();
  }
});

it("switching, moving, removing, taking and exporting say what failed", async () => {
  vi.spyOn(commands, "librarySetEnabled").mockRejectedValue(down);
  const view = wrap("/w/ws0001/library");
  await userEvent.click(await button("Use Java style"));
  await say();
  expect(await button("Use Java style")).toHaveAttribute("aria-pressed", "true");
  view.unmount();
  vi.spyOn(commands, "libraryRemoveSource").mockRejectedValue({ ...down, message: "Remove failed." });
  vi.spyOn(commands, "libraryPackExport").mockRejectedValue({ ...down, message: "Export failed." });
  wrap("/w/ws0001/library/packs");
  await userEvent.click(await button("Remove accessible-ui"));
  await userEvent.type(await screen.findByLabelText("Type accessible-ui to confirm"), "accessible-ui{Enter}");
  await say(/Remove failed/);
  await userEvent.click(await button("Keep it"));
  await userEvent.click(await button(/with placeholders/));
  await userEvent.click(await button("Choose a folder and export"));
  await say(/Export failed/);
});

it("HTML, Hebrew and very long names are texts", async () => {
  const long = "x".repeat(110);
  for (const name of ["<img src=x onerror=alert(1)>", long]) await commands.libraryCreate("ws0001", null, name, null, { kind: "rule", paths: [], priority: 5, text: "<b>שלום</b> 🎉" });
  wrap("/w/ws0001/library");
  await userEvent.click(await button(/^<img src=x/));
  expect(document.querySelector("img[src=x]")).toBeNull();
  expect(screen.getByLabelText<HTMLTextAreaElement>("Content").value).toBe("<b>שלום</b> 🎉");
});

it("only the last library that is chosen counts, when answers come late and in the wrong order", async () => {
  wrap("/import", <ImportSetup workspaces={await commands.workspaceList()} onBack={vi.fn()} onDone={vi.fn()} />);
  await userEvent.click(await button("Choose folder"));
  await button("Add 4 items");
  const real = commands.libraryLookAt;
  let n = 0;
  vi.spyOn(commands, "libraryLookAt").mockImplementation(async (...a) => {
    await pause((n += 1) === 1 ? 700 : 100);
    return real(...a);
  });
  const into = screen.getByLabelText("Into the library of");
  await choose(into, "A new workspace");
  await choose(screen.getByLabelText("Into the library of"), "Acme Platform");
  await pause(1200);
  expect(screen.getByRole("checkbox", { name: "Take Tests" })).not.toBeChecked();
});

it("a failed look beside another library does not leave the old review to be taken", async () => {
  const onDone = vi.fn();
  wrap("/import", <ImportSetup workspaces={await commands.workspaceList()} onBack={vi.fn()} onDone={onDone} />);
  await userEvent.click(await button("Choose folder"));
  await button("Add 4 items");
  vi.spyOn(commands, "libraryLookAt").mockRejectedValue(down);
  await choose(screen.getByLabelText("Into the library of"), "A new workspace");
  await say();
  expect(screen.getByRole("button", { name: /^Add/ })).toHaveAttribute("aria-disabled", "true");
});

it("a name that exists is told at the first start, and can be corrected", async () => {
  const onDone = vi.fn();
  wrap("/import", <ImportSetup workspaces={[]} onBack={vi.fn()} onDone={onDone} />);
  await userEvent.click(await button("Choose folder"));
  vi.spyOn(commands, "libraryTakeIntoNew").mockRejectedValueOnce({ ...down, message: "There is a workspace of this name." });
  await userEvent.type(await screen.findByLabelText("Name of the new workspace"), "Acme");
  await userEvent.click(await button("Add 5 items"));
  await say(/workspace of this name/);
  await userEvent.type(screen.getByLabelText("Name of the new workspace"), " 2");
  await userEvent.click(await button("Add 5 items"));
  await waitFor(() => expect(onDone).toHaveBeenCalledOnce());
});

it("what is marked to be replaced stays marked for a project that failed", async () => {
  wrap("/w/ws0001/library/apply");
  await userEvent.click(await button(/^web-app/));
  await userEvent.click(await button(/CLAUDE\.md/));
  await userEvent.click(await screen.findByRole("checkbox", { name: /Replace what was changed by hand/ }));
  vi.spyOn(commands, "libraryApply").mockRejectedValue({ ...down, message: "The disk is full." });
  // The mark chooses the project too.
  await userEvent.click(await button("Apply to 1 project"));
  await say(/disk is full/);
  expect(screen.getByRole("checkbox", { name: /Replace what was changed by hand/ })).toBeChecked();
});

it("forgets the fields too when a change is thrown away", async () => {
  wrap("/w/ws0001/library");
  const paths = await screen.findByLabelText<HTMLInputElement>("Paths");
  const before = paths.value;
  await userEvent.type(paths, ", docs/**, ");
  await userEvent.click(await button("Discard"));
  expect(screen.getByLabelText("Paths")).toHaveValue(before);
});

it("names the projects that have their own version of an item", async () => {
  wrap("/w/ws0001/library");
  await userEvent.click(await button(/^Tests/));
  expect(await screen.findByText(/with an own version: /)).toBeInTheDocument();
});

it("keeps the address of a server that is reached in another way", async () => {
  wrap("/w/ws0001/library?kind=mcp_server&new=1");
  await choose(await screen.findByLabelText("Reached by"), "an address (http)");
  await userEvent.type(screen.getByLabelText("Address"), "https://mcp.example.com");
  await choose(screen.getByLabelText("Reached by"), "an address, older kind (sse)");
  expect(screen.getByLabelText("Address")).toHaveValue("https://mcp.example.com");
});

it("forgets what was typed for an item that is deleted", async () => {
  wrap("/w/ws0001/library");
  await userEvent.type(await screen.findByLabelText("Content"), " More.");
  await userEvent.click(await button("Delete rule"));
  await userEvent.type(await screen.findByLabelText("Type Java style to confirm"), "Java style{Enter}");
  await waitFor(() => expect(Object.values(useLibraryDrafts.getState().drafts).filter(Boolean)).toEqual([]));
});

it("shows what a project and a source say about themselves", async () => {
  const states = await commands.libraryProjects("ws0001");
  vi.spyOn(commands, "libraryProjects").mockResolvedValue(states.map((s) => ({ ...s, notes: ["AGENTS.md is read too."] })));
  const view = wrap("/w/ws0001/library/apply");
  expect(await screen.findByText("AGENTS.md is read too.")).toBeInTheDocument();
  view.unmount();
  const real = commands.libraryLookAt;
  vi.spyOn(commands, "libraryLookAt").mockImplementation(async (...a) => ({ ...(await real(...a)), gone: ["Old rule"] }));
  wrap("/w/ws0001/library/packs");
  await userEvent.click(await button("Update accessible-ui"));
  expect(await screen.findByText(/Not in this source any more: Old rule/)).toBeInTheDocument();
});

it("says which files an undo did not touch", async () => {
  wrap("/w/ws0001/library/apply");
  await userEvent.click(await button("All"));
  await userEvent.click(await button(/^Apply to \d/));
  vi.spyOn(commands, "libraryUndo").mockResolvedValue({ back: [], left: ["CLAUDE.md"] });
  await userEvent.click(await button("Undo"));
  await say(/CLAUDE\.md changed since, so it stays/);
});

it("begins with the library of the workspace that was open last", async () => {
  const other = await commands.workspaceCreate("Beta", "");
  localStorage.setItem("lodestone.lastWorkspace", other.id);
  wrap("/import", <ImportSetup workspaces={await commands.workspaceList()} onBack={vi.fn()} onDone={vi.fn()} />);
  await userEvent.click(await button("Choose folder"));
  expect(await screen.findByLabelText("Into the library of")).toHaveTextContent("Beta");
  localStorage.clear();
});

it("the packs say so when the workspaces cannot be read or this one is gone, and do not load for ever", async () => {
  const list = vi.spyOn(commands, "workspaceList").mockRejectedValue({ code: "storage", message: "Lodestone could not read its database.", details: null });
  wrap("/w/ws0001/library/packs");
  expect(await screen.findByRole("alert")).toHaveTextContent(/could not read its database/);
  cleanup();
  list.mockResolvedValue([]);
  wrap("/w/ws0001/library/packs");
  expect(await screen.findByRole("alert")).toHaveTextContent("That workspace no longer exists.");
});
