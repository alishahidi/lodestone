import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GitLook, GitNow } from "@/bindings";
import { aProject } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Code } from "./Code";
import { GitBar } from "./GitBar";

const { commands } = vi.hoisted(() => ({
  commands: {
    gitNow: vi.fn(), gitLook: vi.fn(), gitCommit: vi.fn(), gitCommitWords: vi.fn(), gitUndoCommit: vi.fn(), gitPush: vi.fn(), gitTarget: vi.fn(),
    branchMerge: vi.fn(), branchPullDraft: vi.fn(), branchPull: vi.fn(),
  },
}));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const project = { ...aProject("p1", "w1", "acme-web"), trusted_at: 1 };
const now = (change: Partial<GitNow> = {}): GitNow => ({
  branch: "feat/user-change-name", is_shared: false, target: { value: "staging", why: "you chose it" }, targets: ["staging", "main", "release/2.4"],
  finish: { value: "pull_request", why: "seen" }, changed: 0, remote: "origin", unpushed: 0, incoming: 0, ahead: 0, behind: 0, target_unpushed: 0,
  middle: null, pr_url: null, pr_state: null, undoable: null, next: "nothing", beside: "nothing", ...change,
});
const look: GitLook = {
  files: [
    { path: "a.ts", is_new: false, is_deleted: false, is_repository: false },
    { path: "dev.json", is_new: true, is_deleted: false, is_repository: false },
  ],
  patch: "diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1 +1 @@\n-one\n+two\n", cut: false, stamp: "s1", style: ["feat: begin"],
};

beforeEach(() => {
  vi.resetAllMocks();
  commands.gitLook.mockResolvedValue(look);
});

describe("The line that says where the user is in git", () => {
  const bar = (n: GitNow) => {
    commands.gitNow.mockResolvedValue(n);
    renderWithProviders(<GitBar project={project} isCode={false} />);
  };

  it("names the branch, the target and what waits, with one next step", async () => {
    bar(now({ changed: 3, unpushed: 1, behind: 14, next: "look" }));
    expect(await screen.findByText("feat/user-change-name")).toBeVisible();
    expect(screen.getByRole("combobox", { name: "Target of feat/user-change-name" })).toHaveValue("staging");
    for (const text of ["3 files not committed", "1 commit not pushed", "14 behind staging"]) expect(screen.getByText(text)).toBeVisible();
    expect(screen.getByRole("link", { name: "Look at the code" })).toHaveAttribute("href", "/p/p1/code");
    await userEvent.selectOptions(screen.getByRole("combobox"), "release/2.4");
    expect(commands.gitTarget).toHaveBeenCalledWith("p1", "feat/user-change-name", "release/2.4");
  });

  it("asks for a target that nobody knows, and does not name one", async () => {
    bar(now({ target: null, ahead: null, next: "choose_target" }));
    expect(await screen.findByRole("combobox")).toHaveDisplayValue("choose a branch");
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("asks twice before it pushes a branch that the team shares", async () => {
    bar(now({ branch: "master", is_shared: true, target: null, unpushed: 2, next: "push" }));
    await userEvent.click(await screen.findByRole("button", { name: "Push master" }));
    expect(commands.gitPush).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Push master now" }));
    expect(commands.gitPush).toHaveBeenCalledWith("p1", "master");
  });

  it("offers the push of what is committed while other files stay uncommitted", async () => {
    bar(now({ changed: 1, unpushed: 1, next: "look", beside: "push" }));
    expect(await screen.findByRole("link", { name: "Look at the code" })).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Push" }));
    expect(commands.gitPush).toHaveBeenCalledWith("p1", "feat/user-change-name");
  });

  it("has the other way too: a merge without a pull request, and a push without a merge", async () => {
    bar(now({ ahead: 1, next: "pull_request" }));
    await userEvent.click(await screen.findByRole("button", { name: "Merge without one" }));
    expect(commands.branchMerge).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Merge into staging now" }));
    expect(commands.branchMerge).toHaveBeenCalledWith("p1", "feat/user-change-name", "staging");
    cleanup();
    bar(now({ ahead: 1, unpushed: 1, finish: { value: "merge", why: "seen" }, next: "merge" }));
    await userEvent.click(await screen.findByRole("button", { name: "Only push" }));
    expect(commands.gitPush).toHaveBeenCalledWith("p1", "feat/user-change-name");
  });

  it("lets the user choose another target in the pull request", async () => {
    commands.branchPullDraft.mockResolvedValue({ title: "Change a name", text: "", remote: "origin (x)", tool: "gh" });
    commands.branchPull.mockResolvedValue({ url: "https://github.com/acme/web/pull/1", problem: null });
    bar(now({ ahead: 1, next: "pull_request" }));
    await userEvent.click(await screen.findByRole("button", { name: "Create pull request into staging" }));
    await userEvent.selectOptions(await screen.findByLabelText("Goes into"), "main");
    await waitFor(() => expect(screen.getByLabelText("Title")).toHaveValue("Change a name"));
    await userEvent.click(screen.getByRole("button", { name: "Push and create" }));
    expect(commands.branchPull).toHaveBeenCalledWith("p1", "feat/user-change-name", "main", "Change a name", "");
  });
});

describe("What is not committed", () => {
  it("commits only the files that are ticked, as they were shown", async () => {
    commands.gitNow.mockResolvedValue(now({ changed: 2, next: "look" }));
    commands.gitCommit.mockResolvedValue("c1");
    renderWithProviders(<Code project={project} />);
    expect(await screen.findByText("+two")).toBeVisible();
    await userEvent.click(screen.getByRole("checkbox", { name: "Commit dev.json" }));
    const button = screen.getByRole("button", { name: "Commit 1 file" });
    await userEvent.click(button);
    expect(commands.gitCommit).not.toHaveBeenCalled();
    await userEvent.type(screen.getByLabelText("Message"), "feat: two");
    await userEvent.click(button);
    expect(commands.gitCommit).toHaveBeenCalledWith("p1", ["a.ts"], "feat: two", "s1");
  });
});
