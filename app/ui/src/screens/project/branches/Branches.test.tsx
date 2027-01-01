import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BranchIdea, BranchRow } from "@/bindings";
import { useBranches } from "@/stores/branches";
import { aProject } from "@/test/data";
import { choose } from "@/test/pick";
import { renderWithProviders } from "@/test/render";
import { BranchPicker, NewBranchFields } from "../BranchPicker";
import { BranchesScreen } from "@/screens/code/BranchesScreen";

const { commands } = vi.hoisted(() => ({
  commands: {
    gitNow: vi.fn(), gitGet: vi.fn(), gitPush: vi.fn(), gitUndoMerge: vi.fn(), gitFacts: vi.fn(), gitHistory: vi.fn(), branchNews: vi.fn(), branchRename: vi.fn(), branchMove: vi.fn(),
    branchList: vi.fn(), branchSuggest: vi.fn(), branchName: vi.fn(), branchCreate: vi.fn(), branchDelete: vi.fn(),
    branchPullDraft: vi.fn(), branchPullWords: vi.fn(), branchPull: vi.fn(), branchPullCheck: vi.fn(), linkOpen: vi.fn(),
  },
}));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const project = aProject("p1", "w1", "billing-api");
const row = (name: string, change: Partial<BranchRow> = {}): BranchRow => ({
  name, base: "main", is_ours: true, is_current: false, is_shared: false, changed_at: 5, ahead: 1, behind: 0, is_merged: false,
  tasks: [{ id: "t1", key: "BIL-1", title: "Count words", status: "done" }], pr_url: null, pr_state: null, unpushed: null, incoming: null, undoable_merge: null, is_remote: false, ...change,
});
const idea = (name: string): BranchIdea => ({
  choice: { name: "feat/mine", base: "feat/mine", finish: "merge", is_new: false },
  new: { name, base: "main", finish: "merge", is_new: true },
  options: [{ name: "feat/mine", tasks: 0, why_not: null, is_remote: false }, { name: "develop", tasks: 0, why_not: null, is_remote: false }, { name: "odd name", tasks: 0, why_not: "unusual name", is_remote: false }, { name: "feat/words", tasks: 2, why_not: null, is_remote: false }],
});

beforeEach(() => {
  vi.resetAllMocks();
  commands.gitHistory.mockResolvedValue([]);
  commands.gitFacts.mockResolvedValue({ shared: [] });
  commands.gitNow.mockResolvedValue({ branch: "main", targets: [], remote: "origin", changed: 0 });
  useBranches.setState({ chosen: {}, named: {} });
  commands.branchSuggest.mockImplementation(async (_: string, request: string) => idea(`feat/${request.toLowerCase().replaceAll(" ", "-") || "work"}`));
});

describe("The branches of a project", () => {
  it("offers only what fits each branch", async () => {
    commands.branchList.mockResolvedValue([
      row("feat/words"),
      row("feat/busy", { ahead: 0, tasks: [{ id: "t2", key: "BIL-2", title: "Rates", status: "in_progress" }] }),
      row("feat/old", { is_merged: true, ahead: 0 }),
      row("main", { base: null, is_ours: false, is_current: true, is_shared: true, ahead: null, behind: null, tasks: [] }),
    ]);
    renderWithProviders(<BranchesScreen project={project} />);
    const about = async (name: string) => {
      await userEvent.click(within(await screen.findByRole("listitem", { name })).getByRole("button"));
      return screen.getByRole("region", { name: `About ${name}` });
    };
    const can = async (name: string) => within(await about(name)).getAllByRole("button").map((b) => b.textContent).filter(Boolean);
    const own = (words: string[]) => words.filter((w) => /into main|pull request|Delete|Rename/.test(w!));
    expect(own(await can("feat/words") as string[])).toEqual(["Merge into main", "Create pull request", "Delete"]);
    expect(own(await can("feat/busy") as string[])).toEqual(["Merge into main"]);
    expect(own(await can("feat/old") as string[])).toEqual(["Merge into main", "Delete"]);
    expect(own(await can("main") as string[])).toEqual([]);
    expect(await about("feat/words")).toHaveTextContent("1 commit ahead of main");
    // What is not merged is said once more before it goes.
    await userEvent.click(screen.getByRole("button", { name: "Delete feat/words" }));
    expect(commands.branchDelete).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Delete feat/words: Not merged. Delete anyway" }));
    expect(commands.branchDelete).toHaveBeenCalledWith("p1", "feat/words");
  });

  it("shows what a pull request says and where it goes before it leaves", async () => {
    commands.branchList.mockResolvedValue([row("feat/words")]);
    commands.branchPullDraft.mockResolvedValue({ title: "Count words", text: "- Count", remote: "origin (https://github.com/acme/x.git)", tool: "gh" });
    commands.branchPullWords.mockResolvedValue({ title: "feat: count words", text: "Why" });
    commands.branchPull.mockResolvedValue({ url: "https://github.com/acme/x/pull/7", problem: null });
    renderWithProviders(<BranchesScreen project={project} />);
    await userEvent.click(within(await screen.findByRole("listitem", { name: "feat/words" })).getByRole("button"));
    await userEvent.click(await screen.findByRole("button", { name: "Create a pull request for feat/words" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(await dialog.findByLabelText("Title")).toHaveValue("Count words");
    expect(screen.getByRole("dialog")).toHaveTextContent("pushed to origin (https://github.com/acme/x.git)");
    await userEvent.click(dialog.getByRole("button", { name: "Let Claude Code write it" }));
    await waitFor(() => expect(dialog.getByLabelText("Title")).toHaveValue("feat: count words"));
    expect(commands.branchPull).not.toHaveBeenCalled();
    await userEvent.click(dialog.getByRole("button", { name: "Push and create" }));
    expect(commands.branchPull).toHaveBeenCalledWith("p1", "feat/words", "main", "feat: count words", "Why");
    await userEvent.click(await dialog.findByRole("link", { name: "https://github.com/acme/x/pull/7" }));
    expect(commands.linkOpen).toHaveBeenCalledWith("https://github.com/acme/x/pull/7");
  });

  it("merges one branch into another that nobody has checked out, also without a network, and undoes it there", async () => {
    commands.branchList.mockResolvedValue([row("main", { is_current: true, base: null, tasks: [], is_ours: false }), row("live", { is_shared: true, unpushed: 2, undoable_merge: "m1", tasks: [], is_ours: false })]);
    commands.gitNow.mockResolvedValue({ branch: "main", targets: ["live"], remote: "origin", changed: 0 });
    commands.gitGet.mockRejectedValueOnce({ code: "beside_remote", message: "origin did not answer." });
    commands.gitGet.mockResolvedValue(null);
    renderWithProviders(<BranchesScreen project={{ ...project, trusted_at: 1 }} />);
    const list = await screen.findByRole("region", { name: "Shared" });
    await userEvent.click(within(list).getByRole("button"));
    const about = within(screen.getByRole("region", { name: "About live" }));
    // Others see a shared branch at once, so it is asked twice.
    await userEvent.click(about.getByRole("button", { name: "Push live" }));
    expect(commands.gitPush).not.toHaveBeenCalled();
    await userEvent.click(about.getByRole("button", { name: "Push live now" }));
    expect(commands.gitPush).toHaveBeenCalledWith("p1", "live");
    await userEvent.click(about.getByRole("button", { name: "Undo the last merge" }));
    await userEvent.click(about.getByRole("button", { name: "Go back to before the merge" }));
    expect(commands.gitUndoMerge).toHaveBeenCalledWith("p1", "m1", "live");
    await userEvent.click(about.getByRole("button", { name: "Merge into main" }));
    const dialog = within(await screen.findByRole("dialog"));
    await userEvent.click(dialog.getByRole("button", { name: "Merge" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("origin did not answer.");
    await userEvent.click(dialog.getByRole("button", { name: "Use what is on this computer" }));
    expect(commands.gitGet).toHaveBeenLastCalledWith("p1", "live", "main", true);
  });

  it("makes a branch before there is work", async () => {
    commands.branchList.mockResolvedValue([]);
    renderWithProviders(<BranchesScreen project={project} />);
    await userEvent.click(await screen.findByRole("button", { name: "New branch" }));
    const dialog = within(await screen.findByRole("dialog"));
    await userEvent.type(dialog.getByLabelText("Name"), "feat/later");
    await choose(await dialog.findByLabelText("Start from"), "develop");
    await choose(dialog.getByLabelText("When it is finished"), "Keep the branch as it is");
    await userEvent.click(dialog.getByRole("button", { name: "Create branch" }));
    expect(commands.branchCreate).toHaveBeenCalledWith("p1", "feat/later", "develop", "keep");
  });
});

describe("The branch of a request", () => {
  const chosen = () => useBranches.getState().chosen.p1;
  function Request() {
    const [text, setText] = useState("Add rates");
    return (
      <>
        <input aria-label="Request" value={text} onChange={(e) => setText(e.target.value)} />
        <BranchPicker project={project} request={text} />
        <NewBranchFields project={project} request={text} />
      </>
    );
  }

  it("is said without a click, and keeps up with the request until the user names it", async () => {
    renderWithProviders(<Request />);
    // The branch in the folder, without a click.
    expect(await screen.findByText("feat/mine")).toBeInTheDocument();
    expect(chosen()).toBeUndefined();
    await choose(screen.getByLabelText("Work on"), "A new branch");
    expect(chosen()?.name).toBe("feat/add-rates");
    await choose(screen.getByLabelText("Start from"), "develop");
    await userEvent.type(screen.getByLabelText("Request"), " again");
    await waitFor(() => expect(chosen()).toEqual({ name: "feat/add-rates-again", base: "develop", finish: "merge", is_new: true }));
    const name = screen.getByLabelText("Name of the branch");
    await userEvent.clear(name);
    await userEvent.type(name, "my/own");
    await userEvent.type(screen.getByLabelText("Request"), " later");
    await waitFor(() => expect(commands.branchSuggest).toHaveBeenLastCalledWith("p1", "Add rates again later"));
    expect(chosen()?.name).toBe("my/own");
  });

  it("can go on in a branch that is there", async () => {
    renderWithProviders(<><BranchPicker project={project} request="Add rates" /><NewBranchFields project={project} request="Add rates" /></>);
    const on = await screen.findByLabelText("Work on");
    await userEvent.click(on);
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["A new branch", "feat/mineyou are here", "develop", "feat/words2 tasks"]);
    await userEvent.keyboard("{Escape}");
    await choose(on, "feat/words");
    expect(chosen()).toMatchObject({ name: "feat/words", is_new: false });
    expect(screen.queryByLabelText("Name of the branch")).toBeNull();
    expect(screen.getByText("For changes, your folder switches to it")).toBeInTheDocument();
    await choose(on, "feat/mine");
    expect(chosen()).toBeUndefined();
  });
});
