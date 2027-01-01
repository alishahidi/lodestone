import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { configure, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { Toaster } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type LibraryItem } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { ProjectScreen } from "@/screens/project/ProjectScreen";
import { useInboxStore } from "@/stores/inbox";
import { useLibraryDrafts } from "@/stores/library";
import { LibraryScreen } from "./LibraryScreen";
import { choose } from "@/test/pick";

const show = (route: string) =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter initialEntries={[route]}>
        <Routes>
          <Route path="/w/:ws/library/:tab?" element={<LibraryScreen />} />
          <Route path="/w/:ws/inbox/:drop" element={<p>In the Inbox</p>} />
          <Route path="/p/:id/:tab?" element={<ProjectScreen />} />
        </Routes>
      </MemoryRouter>
      <Toaster />
    </QueryClientProvider>,
  );
const items = () => commands.libraryItems("ws0001");
const named = async (name: string): Promise<LibraryItem[]> => (await items()).filter((i) => i.name === name);
const stateOf = async (name: string) => (await commands.libraryProjects("ws0001")).find((p) => p.name === name)!;
const list = (name: string) => screen.getByRole("region", { name });
const button = (name: string | RegExp) => screen.findByRole("button", { name });

// The stand-in takes its time for each command, and other tests run at the same time.
configure({ asyncUtilTimeout: 4000 });

beforeEach(() => {
  installMockIpc();
  useLibraryDrafts.setState({ drafts: {} });
});
afterEach(() => {
  vi.restoreAllMocks();
  clearMocks();
});

it("starts to align the whole library, and opens it in the Inbox", async () => {
  const read = vi.spyOn(commands, "inboxRead");
  show("/w/ws0001/library");
  await userEvent.click(await button("Align everything"));
  expect(await screen.findByText("In the Inbox")).toBeInTheDocument();
  expect(read).toHaveBeenCalledOnce();
  expect((await commands.inboxList("ws0001"))[0]?.dropped.kind).toBe("alignment");
});

describe("In the user's own words", () => {
  const box = () => screen.findByLabelText("Tell Lodestone what to change");

  it("proposes the change of the item that is open, and changes nothing by itself", async () => {
    const wish = vi.spyOn(commands, "inboxWish");
    show("/w/ws0001/library");
    await screen.findByRole("form", { name: "Java style" });
    expect(await box()).toHaveAccessibleDescription(/Nothing is saved before you accept it\. "This" means Java style\./);
    await userEvent.type(await box(), "Make this rule shorter");
    await userEvent.click(await button("Show me the change"));
    expect(await screen.findByText("In the Inbox")).toBeInTheDocument();
    const [item] = await named("Java style");
    expect(wish).toHaveBeenCalledWith("ws0001", "Make this rule shorter", item?.id);
    const [entry] = await commands.inboxList("ws0001");
    expect(entry?.dropped.kind).toBe("wish");
    await waitFor(async () => expect((await commands.inboxOpen(entry!.dropped.id)).review.proposals).toHaveLength(1), { timeout: 3000 });
    expect((await named("Java style"))[0]?.version).toBe(1);
  });

  it("keeps the words when they could not be sent", async () => {
    vi.spyOn(commands, "inboxWish").mockRejectedValue({ code: "storage", message: "The disk is full." });
    show("/w/ws0001/library");
    await userEvent.type(await box(), "Add a rule about tests");
    await userEvent.click(await button("Show me the change"));
    expect(await screen.findByText("The disk is full.")).toBeInTheDocument();
    expect(await box()).toHaveValue("Add a rule about tests");
    useInboxStore.getState().setWish("ws0001", "");
  });
});

describe("Items", () => {
  it("saves a change, and says that the next session gets it", async () => {
    show("/w/ws0001/library");
    const form = await screen.findByRole("form", { name: "Java style" });
    const save = within(form).getByRole("button", { name: "Save" });
    expect(save).toHaveAttribute("aria-disabled", "true");
    const paths = within(form).getByLabelText("Paths");
    await userEvent.clear(paths);
    await userEvent.type(paths, "src/**/*.{{java,kt}, ");
    expect(paths).toHaveValue("src/**/*.{java,kt}, ");
    expect(within(list("Rules")).getByText("every project, not saved")).toBeInTheDocument();
    await userEvent.click(save);
    expect(await screen.findByText(/Java style saved. The next session gets it/)).toBeInTheDocument();
    const [saved] = await named("Java style");
    expect(saved).toMatchObject({ version: 2, body: { paths: ["src/**/*.{java,kt}"], priority: 40 } });
    expect(save).toHaveAttribute("aria-disabled", "true");
  });

  it("keeps what is typed while another item is open, until it is discarded", async () => {
    show("/w/ws0001/library");
    await userEvent.type(await screen.findByLabelText("Content"), " And more.");
    await userEvent.click(await button(/^Tests/));
    expect(await screen.findByRole("form", { name: "Tests" })).toBeInTheDocument();
    await userEvent.click(await button(/^Java style/));
    expect(screen.getByLabelText<HTMLTextAreaElement>("Content").value).toMatch(/And more\.$/);
    await userEvent.click(await button("Discard"));
    expect(screen.getByLabelText<HTMLTextAreaElement>("Content").value).not.toMatch(/And more/);
    expect(screen.getByRole("button", { name: "Save" })).toHaveFocus();
  });

  it("stays with an item whose new name moves it down the list", async () => {
    const real = commands.libraryItems;
    vi.spyOn(commands, "libraryItems").mockImplementation(async (id) =>
      (await real(id)).sort((a, b) => a.name.localeCompare(b.name)),
    );
    show("/w/ws0001/library");
    const name = within(await screen.findByRole("form", { name: "Commit messages" })).getByLabelText("Name");
    await userEvent.clear(name);
    await userEvent.type(name, "Zero{Enter}");
    expect(await screen.findByRole("form", { name: "Zero" })).toBeInTheDocument();
    expect(name).toHaveFocus();
    // The list is read again a moment later.
    await waitFor(() => expect(within(list("Rules")).getAllByRole("button").at(-1)).toHaveAttribute("aria-current", "true"));
  });

  it("refuses a secret, and keeps the text", async () => {
    show("/w/ws0001/library");
    const content = await screen.findByLabelText("Content");
    await userEvent.type(content, " sk-ant-0123456789abcdefghij");
    await userEvent.click(await button("Save"));
    expect(await screen.findByRole("alert")).toHaveTextContent(/looks like it holds a secret/);
    expect(content).toHaveDisplayValue(/sk-ant/);
    expect((await named("Java style"))[0]?.version).toBe(1);
  });

  it("adds an item for some projects, and has the keyboard on it", async () => {
    show("/w/ws0001/library?kind=agent");
    await userEvent.click(await button("New agent"));
    await userEvent.type(screen.getByLabelText("Name"), "planner");
    await choose(screen.getByLabelText("Used by"), "Only some projects");
    expect(screen.getByText(/no project uses it/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: "infra" }));
    await userEvent.type(screen.getByLabelText("When to use it"), "Plans work.");
    expect(screen.getByText(/it may use every tool/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: "Read" }));
    await userEvent.type(screen.getByLabelText("Other tools"), "WebFetch");
    await userEvent.type(screen.getByLabelText("Prompt"), "Break the request into tasks.");
    await userEvent.click(await button("Save"));
    expect(await screen.findByRole("form", { name: "planner" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Save" })).toHaveFocus());
    const [saved] = await named("planner");
    expect(saved?.used_by).toHaveLength(1);
    expect(saved?.body).toMatchObject({ kind: "agent", model: null, tools: ["Read", "WebFetch"] });
    // The next new one begins empty.
    await userEvent.click(await button("New agent"));
    expect(screen.getByLabelText("Name")).toHaveValue("");
  });

  it("shows the fields of a hook and of a server", async () => {
    show("/w/ws0001/library?kind=hook");
    await userEvent.click(await button(/^Test changed modules/));
    expect(screen.getByLabelText("Known failures")).toHaveAccessibleDescription(/test-changed-modules-known-failures\.txt/);
    expect(screen.getByLabelText("Timeout in seconds")).toHaveValue(120);
    await choose(screen.getByLabelText("Kind"), "MCP servers");
    expect(await screen.findByLabelText("Arguments")).toHaveValue("postgres-mcp\n--read-only");
    await choose(screen.getByLabelText("Reached by"), "an address (http)");
    await userEvent.type(screen.getByLabelText("Address"), "https://mcp.example.com");
    await userEvent.type(screen.getByLabelText("Headers"), "Authorization: Bearer ${{TOKEN}");
    await userEvent.click(await button("Save"));
    await waitFor(async () =>
      expect((await named("postgres-local"))[0]?.body).toEqual({
        kind: "mcp_server",
        server: { type: "http", url: "https://mcp.example.com", headers: { Authorization: "Bearer ${TOKEN}" } },
      }),
    );
  });

  it("shows the files of a skill, and says which tasks get it", async () => {
    show("/w/ws0001/library?kind=skill");
    const tags = await screen.findByLabelText("Only for tasks with these tags");
    expect(tags).toHaveValue("db");
    expect(tags).toHaveAccessibleDescription(/not written into your projects/);
    expect(within(list("Skills")).getByText(/for db tasks/)).toBeInTheDocument();
    await userEvent.type(tags, ", sql");
    await userEvent.click(screen.getByText("scripts/check-locks.sh"));
    expect(screen.getByText(/grep -n 'ALTER TABLE'/)).toBeVisible();
    await userEvent.click(await button("Remove templates/migration.sql"));
    await userEvent.click(await button("Save"));
    await waitFor(async () => {
      const [saved] = await named("migration-writer");
      expect(saved?.body).toMatchObject({ tags: ["db", "sql"], files: [{ path: "scripts/check-locks.sh", executable: true }] });
    });
    await userEvent.clear(tags);
    expect(tags).toHaveAccessibleDescription(/written into your projects, for every session/);
  });

  it("switches an item off, and deletes one after its name was typed", async () => {
    show("/w/ws0001/library");
    await userEvent.click(await button("Use Java style"));
    await waitFor(() => expect(screen.getByRole("button", { name: "Use Java style" })).toHaveAttribute("aria-pressed", "false"));
    expect(within(list("Rules")).getByText("every project, off")).toBeInTheDocument();
    await userEvent.click(await button("Delete rule"));
    const dialog = screen.getByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox"), "Java style");
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete rule" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await named("Java style")).toEqual([]);
  });

  it("stays with the same kind after one of its items was deleted", async () => {
    show("/w/ws0001/library?kind=command");
    await userEvent.click(await button(/^handoff/));
    await userEvent.click(await button("Delete command"));
    await userEvent.type(within(screen.getByRole("dialog")).getByRole("textbox"), "handoff{Enter}");
    expect(await screen.findByRole("form", { name: "verify" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(within(list("Commands")).getAllByRole("listitem")).toHaveLength(1));
  });

  it("says when the library cannot be read, and tries again", async () => {
    vi.spyOn(commands, "libraryItems").mockRejectedValueOnce({ code: "storage", message: "The database is locked." });
    show("/w/ws0001/library");
    expect(await screen.findByText("The database is locked.")).toBeInTheDocument();
    await userEvent.click(await button("Try again"));
    expect(await screen.findByRole("form", { name: "Java style" })).toBeInTheDocument();
  });
});

describe("the library of a project", () => {
  it("changes an inherited item for this project only, and gives it back", async () => {
    show("/p/pr0004/library");
    const form = await screen.findByRole("form", { name: "Java style" });
    expect(within(form).getByText("inherited")).toBeInTheDocument();
    expect(within(form).queryByLabelText("Name")).toBeNull();
    await userEvent.type(within(form).getByLabelText("Content"), " Only here.");
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    expect(await within(form).findByText("overridden here")).toBeInTheDocument();
    const all = await named("Java style");
    expect(all.map((i) => i.project_id)).toEqual(expect.arrayContaining([null, "pr0004"]));
    expect(all.find((i) => !i.project_id)?.version).toBe(1);

    await userEvent.click(within(form).getByRole("button", { name: "Delete this version" }));
    const dialog = screen.getByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox"), "Java style");
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete this version" }));
    expect(await within(await screen.findByRole("form", { name: "Java style" })).findByText("inherited")).toBeInTheDocument();
  });

  it("switches an item off here, and what is typed can still be saved", async () => {
    show("/p/pr0004/library");
    await userEvent.type(await screen.findByLabelText("Content"), " Only here.");
    await userEvent.click(await button("Use Java style"));
    expect(await screen.findByText("overridden here, off, not saved")).toBeInTheDocument();
    await userEvent.click(await button("Save"));
    expect(await screen.findByText("overridden here, off")).toBeInTheDocument();
    const own = (await named("Java style")).find((i) => i.project_id);
    expect(own).toMatchObject({ enabled: false, version: 2 });
    expect((await named("Java style")).find((i) => !i.project_id)?.enabled).toBe(true);
  });
});

describe("Projects", () => {
  it("takes an item away from one project, and gives it back to all", async () => {
    show("/w/ws0001/library/projects");
    const tick = await screen.findByRole("checkbox", { name: "web-app gets Java style" });
    const other = screen.getByRole("checkbox", { name: "mobile gets Java style" });
    expect(tick).toBeChecked();
    // Two at once: the second one must not bring the first one back.
    await userEvent.click(tick);
    await userEvent.click(other);
    const [web, mobile] = [(await stateOf("web-app")).project_id, (await stateOf("mobile")).project_id];
    await waitFor(async () => {
      const used = (await named("Java style"))[0]?.used_by;
      expect(used?.length).toBeGreaterThan(0);
      expect(used).not.toContain(web);
      expect(used).not.toContain(mobile);
    });
    // The library was written into this one before, so its file has to go.
    expect((await stateOf("web-app")).files.find((f) => f.path === ".claude/rules/java-style.md")?.state).toBe("removed");
    await userEvent.click(tick);
    await userEvent.click(other);
    await waitFor(async () => expect((await named("Java style"))[0]?.used_by).toBeNull());
    expect(tick).toBeChecked();
  });

  it("switches a project's own version, and leaves the library's as it is", async () => {
    const [style] = await named("Java style");
    const web = (await stateOf("web-app")).project_id;
    await commands.libraryOverride(style!.id, web, style!.body, true);
    show("/w/ws0001/library/projects");
    await userEvent.click(await screen.findByRole("checkbox", { name: "web-app gets Java style" }));
    await waitFor(async () => expect((await items()).find((i) => i.project_id === web && i.overrides_id === style!.id)?.enabled).toBe(false));
    expect((await items()).find((i) => i.id === style!.id)).toMatchObject({ used_by: null, enabled: true });
  });
});

describe("Precedence", () => {
  it("moves a source, and says who wins now", async () => {
    show("/w/ws0001/library/precedence");
    expect(await screen.findByText(/Workspace rules win/)).toBeInTheDocument();
    const up = await button("Move Module conventions up");
    await userEvent.click(up);
    await userEvent.click(up);
    expect(await screen.findByText(/Module conventions win/)).toBeInTheDocument();
    expect(up).toHaveFocus();
    await waitFor(async () =>
      expect((await commands.libraryOrder("ws0001")).slice(0, 3)).toEqual(["request", "module_conventions", "workspace_rules"]),
    );
  });
});

describe("Apply", () => {
  it("writes into the projects that are chosen, and takes it back", async () => {
    show("/w/ws0001/library/apply");
    // Nothing is chosen for the user.
    expect(await button("Choose a project first")).toHaveAttribute("aria-disabled", "true");
    for (const box of screen.getAllByRole("checkbox", { name: /^Apply to/ })) expect(box).not.toBeChecked();
    await userEvent.click(await button("Choose a project first"));
    expect((await stateOf("billing-api")).applied).toBe(false);
    await userEvent.click(await button("All"));
    expect(await button("Apply to 3 projects")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Apply to shared-lib" })).toBeDisabled();
    await userEvent.click(screen.getByRole("checkbox", { name: "Apply to mobile" }));
    expect(screen.getByText(/^This writes into billing-api \(17 files\), web-app \(\d+ files?\)\.$/)).toBeInTheDocument();
    await userEvent.click(await button("Apply to 2 projects"));
    expect(await screen.findByText("Library applied")).toBeInTheDocument();
    expect(await screen.findByText(/^Commit 17 files in billing-api/)).toBeInTheDocument();
    expect((await stateOf("billing-api")).files.every((f) => f.state === "same")).toBe(true);
    expect((await stateOf("mobile")).applied).toBe(false);
    // What was written by hand is still there.
    expect((await stateOf("web-app")).files.find((f) => f.path === "CLAUDE.md")?.state).toBe("by_hand");

    await userEvent.click(await button("Undo"));
    expect(await screen.findByText("2 projects as before.")).toBeInTheDocument();
    expect((await stateOf("billing-api")).applied).toBe(false);
  });

  it("replaces what was changed by hand only when that is chosen", async () => {
    show("/w/ws0001/library/apply?project=pr0008");
    expect(await screen.findByRole("heading", { name: "Files in infra" })).toBeInTheDocument();
    const infra = screen.getByRole("checkbox", { name: "Apply to infra" });
    expect(infra).toBeDisabled();
    expect(screen.getByText("The file stays as it is. This is what would change.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: /Replace what was changed by hand/ }));
    expect(infra).toBeChecked();
    expect(await button("Apply to 1 project")).toBeInTheDocument();
    await userEvent.click(await button("All"));
    await userEvent.click(await button("Apply to 4 projects"));
    await screen.findByText("Library applied");
    expect((await stateOf("infra")).files.every((f) => f.state === "same")).toBe(true);
  });

  it("says which project failed, and applies the others", async () => {
    const real = commands.libraryApply;
    vi.spyOn(commands, "libraryApply").mockImplementation((id, ...rest) =>
      id === "pr0004" ? Promise.reject({ code: "file", message: "The disk is full." }) : real(id, ...rest),
    );
    show("/w/ws0001/library/apply");
    await userEvent.click(await button("All"));
    await userEvent.click(await button("Apply to 3 projects"));
    expect(await screen.findByText("The disk is full.")).toBeInTheDocument();
    expect(screen.getByText(/in 2 projects\./)).toBeInTheDocument();
  });

  it("shows a project whose folder is gone, and the others", async () => {
    const [first, ...others] = await commands.libraryProjects("ws0001");
    vi.spyOn(commands, "libraryProjects").mockResolvedValue([
      { ...first!, error: "The folder is gone.", files: [] },
      { ...others[0]!, files: [{ ...others[0]!.files[0]!, state: "refused", why: "It is a link.", changes: false }], ignored: ["CLAUDE.md"], uncommitted: ["CLAUDE.md"] },
    ]);
    show("/w/ws0001/library/apply?project=pr0004");
    expect(await screen.findByText("The folder is gone.")).toBeInTheDocument();
    await userEvent.click(await button(/^web-app/));
    expect(screen.getByText("It is a link.")).toBeInTheDocument();
    expect(screen.getByText(/Git ignores CLAUDE.md/)).toBeInTheDocument();
    expect(screen.queryByText(/^Commit/)).toBeNull();
  });
});

describe("Drift", () => {
  const section = (name: RegExp) => screen.findByRole("region", { name });

  it("takes a change by hand into the library", async () => {
    show("/w/ws0001/library/drift");
    const web = await section(/^web-app: 2 lines added to CLAUDE.md/);
    await userEvent.click(within(web).getByRole("button", { name: "Pull into library" }));
    expect(await screen.findByText("Acme Platform is changed in the library.")).toBeInTheDocument();
    expect((await named("Acme Platform"))[0]?.body).toMatchObject({ text: expect.stringContaining("Storybook runs on port 6007.") });
  });

  it("keeps a change for this project only", async () => {
    show("/w/ws0001/library/drift");
    const web = await section(/^web-app: 2 lines/);
    await userEvent.click(within(web).getByRole("button", { name: "Keep only here" }));
    expect(await screen.findByText("web-app has its own Acme Platform now.")).toBeInTheDocument();
    expect(await named("Acme Platform")).toHaveLength(2);
    expect((await stateOf("shared-lib")).files.every((f) => f.state === "same")).toBe(true);
  });

  it("asks once more before it throws a change away, and says what cannot be taken over", async () => {
    show("/w/ws0001/library/drift");
    const infra = await section(/^infra: .*settings.json/);
    expect(within(infra).getByRole("button", { name: "Pull into library" })).toBeDisabled();
    expect(within(infra).getByText(/Values in a JSON file/)).toBeInTheDocument();
    // A double click is one answer, not two.
    await userEvent.dblClick(within(infra).getByRole("button", { name: "Revert to library" }));
    expect((await stateOf("infra")).files.some((f) => f.state === "by_hand")).toBe(true);
    await userEvent.click(within(infra).getByRole("button", { name: "Replace it now" }));
    await waitFor(async () => expect((await stateOf("infra")).files.every((f) => f.state === "same")).toBe(true));
  });
});

describe("Effective instructions", () => {
  it("follows the path that is typed", async () => {
    show("/w/ws0001/library/effective");
    expect(await screen.findByText(/It does not have to be there yet/)).toBeInTheDocument();
    const path = screen.getByLabelText("File path");
    await userEvent.type(path, "README.md");
    expect(await screen.findByRole("link", { name: "Change Money and rounding" })).toHaveAttribute("href", expect.stringContaining("/w/ws0001/library?item="));
    expect(screen.queryByRole("link", { name: "Change Persistence" })).toBeNull();
    await userEvent.clear(path);
    await userEvent.type(path, "src/db/InvoiceRepository.java");
    expect(await screen.findByRole("link", { name: "Change Persistence" })).toBeInTheDocument();
    expect(screen.getByText("rule for some paths, priority 60")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Show all of Acme Platform" }));
    expect(screen.getByRole("button", { name: "Show less of Acme Platform" })).toHaveAttribute("aria-expanded", "true");
  });
});
