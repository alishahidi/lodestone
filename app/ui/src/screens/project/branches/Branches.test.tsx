import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BranchIdea, BranchRow } from "@/bindings";
import { useBranches } from "@/stores/branches";
import { aProject } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { BranchPicker } from "../BranchPicker";
import { Branches } from "./Branches";

const { commands } = vi.hoisted(() => ({
  commands: {
    branchList: vi.fn(), branchSuggest: vi.fn(), branchName: vi.fn(), branchCreate: vi.fn(), branchDelete: vi.fn(),
    branchPullDraft: vi.fn(), branchPullWords: vi.fn(), branchPull: vi.fn(), branchPullCheck: vi.fn(), linkOpen: vi.fn(),
  },
}));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const project = aProject("p1", "w1", "billing-api");
const row = (name: string, change: Partial<BranchRow> = {}): BranchRow => ({
  name, base: "main", finish: "merge", is_ours: true, is_current: false, is_shared: false, changed_at: 5, ahead: 1, behind: 0, is_merged: false,
  tasks: [{ id: "t1", key: "BIL-1", title: "Count words", status: "done" }], pr_url: null, pr_state: null, ...change,
});
const idea = (name: string): BranchIdea => ({
  choice: { name: "feat/mine", base: "feat/mine", finish: "merge", is_new: false },
  new: { name, base: "main", finish: "merge", is_new: true },
  options: [{ name: "feat/mine", tasks: 0, why_not: null }, { name: "develop", tasks: 0, why_not: null }, { name: "odd name", tasks: 0, why_not: "unusual name" }, { name: "feat/words", tasks: 2, why_not: null }],
});

beforeEach(() => {
  vi.resetAllMocks();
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
    renderWithProviders(<Branches project={project} />);
    const buttons = async (name: string) => within(await screen.findByRole("listitem", { name })).getAllByRole("button").map((b) => b.textContent).filter(Boolean);
    expect(await buttons("feat/words")).toEqual(["Merge into main", "Create pull request", "Delete"]);
    expect(await buttons("feat/busy")).toEqual([]);
    expect(await buttons("feat/old")).toEqual(["Delete"]);
    expect(await buttons("main")).toEqual([]);
    expect(screen.getByRole("listitem", { name: "feat/words" })).toHaveTextContent("1 commit ahead of main");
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
    renderWithProviders(<Branches project={project} />);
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

  it("makes a branch before there is work", async () => {
    commands.branchList.mockResolvedValue([]);
    renderWithProviders(<Branches project={project} />);
    await userEvent.click(await screen.findByRole("button", { name: "New branch" }));
    const dialog = within(await screen.findByRole("dialog"));
    await userEvent.type(dialog.getByLabelText("Name"), "feat/later");
    await userEvent.selectOptions(await dialog.findByLabelText("Start from"), "develop");
    await userEvent.selectOptions(dialog.getByLabelText("When it is finished"), "keep");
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
      </>
    );
  }

  it("is said without a click, and keeps up with the request until the user names it", async () => {
    renderWithProviders(<Request />);
    // The branch in the folder, without a click.
    expect(await screen.findByText("feat/mine")).toBeInTheDocument();
    expect(chosen()).toBeUndefined();
    await userEvent.click(screen.getByRole("button", { name: "Change the branch" }));
    await userEvent.selectOptions(screen.getByLabelText("Work on"), "A new branch");
    expect(chosen()?.name).toBe("feat/add-rates");
    await userEvent.selectOptions(screen.getByLabelText("Start from"), "develop");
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
    renderWithProviders(<BranchPicker project={project} request="Add rates" />);
    await userEvent.click(await screen.findByRole("button", { name: "Change the branch" }));
    const on = screen.getByLabelText("Work on");
    expect(within(on).getAllByRole("option").map((o) => o.textContent)).toEqual(["feat/mine, as now", "A new branch", "develop", "feat/words, with 2 tasks"]);
    await userEvent.selectOptions(on, "feat/words");
    expect(chosen()).toMatchObject({ name: "feat/words", is_new: false });
    expect(screen.queryByLabelText("Name of the branch")).toBeNull();
    expect(screen.getByText(/Switches your folder to/)).toBeInTheDocument();
    await userEvent.selectOptions(on, "feat/mine, as now");
    expect(chosen()).toBeUndefined();
  });
});
