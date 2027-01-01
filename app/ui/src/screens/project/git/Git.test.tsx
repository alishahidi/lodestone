import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GitLook, GitNow, MergeDraft } from "@/bindings";
import { aProject } from "@/test/data";
import { usePlanning } from "@/stores/planning";
import { choose, take } from "@/test/pick";
import { renderWithProviders } from "@/test/render";
import { CodeScreen } from "@/screens/code/CodeScreen";
import { useCode } from "@/stores/code";
import { GitBar } from "./GitBar";

const { commands } = vi.hoisted(() => ({
  commands: {
    gitNow: vi.fn(), gitLook: vi.fn(), gitCommit: vi.fn(), gitCommitWords: vi.fn(), gitUndoCommit: vi.fn(), gitPush: vi.fn(), gitTarget: vi.fn(),
    branchMerge: vi.fn(), branchMove: vi.fn(), branchSuggest: vi.fn(), branchPullDraft: vi.fn(), branchPull: vi.fn(),
    codeRead: vi.fn(), codeFiles: vi.fn(), codeSave: vi.fn(), codeTakeOut: vi.fn(), codePutBack: vi.fn(), codeOpen: vi.fn(), codeStop: vi.fn(), codeChange: vi.fn(), codeReview: vi.fn(),
    walkList: vi.fn(), gitGet: vi.fn(), gitUndoMerge: vi.fn(), mergeDraft: vi.fn(), mergeDecide: vi.fn(), mergeExplain: vi.fn(), mergeCheck: vi.fn(), mergeFinish: vi.fn(), mergeDrop: vi.fn(),
  },
}));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const project = { ...aProject("p1", "w1", "acme-web"), trusted_at: 1 };
const now = (change: Partial<GitNow> = {}): GitNow => ({
  branch: "feat/user-change-name", is_shared: false, target: { value: "staging", why: "you chose it" }, targets: ["staging", "main", "release/2.4"],
  finish: { value: "pull_request", why: "seen" }, changed: 0, remote: "origin", unpushed: 0, incoming: 0, ahead: 0, behind: 0, target_unpushed: 0,
  middle: null, pr_url: null, pr_state: null, undoable: null, undoable_merge: null, next: "nothing", beside: "nothing", ...change,
});
const look: GitLook = {
  files: [
    { path: "a.ts", is_new: false, is_deleted: false, is_repository: false, may_hold_secrets: false },
    { path: "dev.json", is_new: true, is_deleted: false, is_repository: false, may_hold_secrets: false },
  ],
  patch: "diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1 +1 @@\n-one\n+two\n", cut: false, stamp: "s1", style: ["feat: begin"],
};

beforeEach(() => {
  vi.resetAllMocks();
  commands.gitLook.mockResolvedValue(look);
  commands.mergeDraft.mockResolvedValue(null);
  commands.walkList.mockResolvedValue([]);
  commands.codeRead.mockResolvedValue({ path: "a.ts", text: "two\n", stamp: "t1", is_secret: false });
});

describe("The line that says where the user is in git", () => {
  const bar = (n: GitNow) => {
    commands.gitNow.mockResolvedValue(n);
    renderWithProviders(<GitBar project={project} isCode={false} />);
  };

  it("names the branch, the target and what waits, with one next step", async () => {
    bar(now({ changed: 3, unpushed: 1, behind: 14, next: "look" }));
    expect(await screen.findByText("feat/user-change-name")).toBeVisible();
    expect(screen.getByRole("combobox", { name: "Target of feat/user-change-name" })).toHaveTextContent("staging");
    for (const text of ["3 files not committed", "1 commit not pushed", "14 behind staging"]) expect(screen.getByText(text)).toBeVisible();
    expect(screen.getByRole("link", { name: "Look at the code" })).toHaveAttribute("href", "/p/p1/code");
    await choose(screen.getByRole("combobox"), "release/2.4");
    expect(commands.gitTarget).toHaveBeenCalledWith("p1", "feat/user-change-name", "release/2.4");
  });

  it("moves what is not committed to another branch", async () => {
    const fresh = { name: "feat/names", base: "main", finish: "merge", is_new: true };
    commands.branchSuggest.mockResolvedValue({ choice: { ...fresh, name: "staging", is_new: false }, new: fresh, options: ["staging", "feat/old"].map((name) => ({ name, tasks: 0, why_not: null })) });
    commands.branchMove.mockRejectedValueOnce({ code: "git", message: "Your file a.ts would be lost." }).mockResolvedValue(null);
    bar(now({ branch: "staging", is_shared: true, changed: 2, next: "look" }));
    await take("More for git", /^Move to another branch/);
    expect(await screen.findByText(/new, from staging/)).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Move" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Nothing was moved. Your file a.ts would be lost.");
    await choose(screen.getByRole("combobox", { name: "Move it to" }), "feat/old");
    expect(screen.getByText(/is there, your folder switches to it/)).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Move" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(commands.branchMove.mock.calls).toEqual([[["p1"], "feat/names"], [["p1"], "feat/old"]]);
  });

  it("asks for a target that nobody knows, and does not name one", async () => {
    bar(now({ target: null, ahead: null, next: "choose_target" }));
    expect(await screen.findByRole("combobox")).toHaveTextContent("Choose a branch");
    // Only the menu: no step is offered into a branch that nobody chose.
    expect(screen.getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual(["More for git"]);
  });

  it("brings in what is new in the target with one click, whatever its name is, and only when something is new", async () => {
    commands.gitGet.mockResolvedValue(null);
    bar(now({ target: { value: "team/next", why: "you chose it" }, behind: 2 }));
    await userEvent.click(await screen.findByRole("button", { name: "Bring in team/next" }));
    expect(commands.gitGet).toHaveBeenCalledWith("p1", "team/next", null, false);
    cleanup();
    bar(now());
    await screen.findByText("feat/user-change-name");
    expect(screen.queryByRole("button", { name: /^Bring in/ })).toBeNull();
  });

  it("merges any branch into any other one, and begins with the one in the folder", async () => {
    bar(now());
    await screen.findByText("feat/user-change-name");
    await take("More for git", /^Merge branches/);
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByLabelText("Bring it into")).toHaveTextContent("feat/user-change-name");
    await userEvent.click(dialog.getByRole("button", { name: "Merge" }));
    expect(commands.gitGet).not.toHaveBeenCalled();
    // Two buttons wait for the same thing, and it is said once.
    expect(dialog.getAllByText("Choose the branch to take from")).toHaveLength(1);
    expect(dialog.getByRole("button", { name: "Let Claude Code look first" })).toHaveAccessibleDescription("Choose the branch to take from");
    await choose(dialog.getByLabelText("Take everything from"), "staging");
    await choose(dialog.getByLabelText("Bring it into"), "release/2.4");
    commands.gitGet.mockRejectedValueOnce({ code: "invalid", message: "origin has newer commits of release/2.4." });
    await userEvent.click(dialog.getByRole("button", { name: "Merge" }));
    expect(commands.gitGet).toHaveBeenCalledWith("p1", "staging", "release/2.4", false);
    expect(await dialog.findByRole("alert")).toHaveTextContent("origin has newer commits of release/2.4.");
    commands.gitGet.mockResolvedValue(null);
    await userEvent.click(dialog.getByRole("button", { name: "Merge" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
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
    await take("More for git", /^Push/);
    expect(commands.gitPush).toHaveBeenCalledWith("p1", "feat/user-change-name");
  });

  it("has the other way too: a merge without a pull request, and a push without a merge", async () => {
    bar(now({ ahead: 1, next: "pull_request" }));
    await take("More for git", /^Merge without a pull request/);
    expect(commands.branchMerge).not.toHaveBeenCalled();
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Merge into staging now" }));
    expect(commands.branchMerge).toHaveBeenCalledWith("p1", "feat/user-change-name", "staging");
    cleanup();
    bar(now({ ahead: 1, unpushed: 1, finish: { value: "merge", why: "seen" }, next: "merge" }));
    await take("More for git", /^Only push/);
    expect(commands.gitPush).toHaveBeenCalledWith("p1", "feat/user-change-name");
  });

  it("lets the user choose another target in the pull request", async () => {
    commands.branchPullDraft.mockResolvedValue({ title: "Change a name", text: "", remote: "origin (x)", tool: "gh" });
    commands.branchPull.mockResolvedValue({ url: "https://github.com/acme/web/pull/1", problem: null });
    bar(now({ ahead: 1, next: "pull_request" }));
    await userEvent.click(await screen.findByRole("button", { name: "Create pull request into staging" }));
    await choose(await screen.findByLabelText("Goes into"), "main");
    await waitFor(() => expect(screen.getByLabelText("Title")).toHaveValue("Change a name"));
    await userEvent.click(screen.getByRole("button", { name: "Push and create" }));
    expect(commands.branchPull).toHaveBeenCalledWith("p1", "feat/user-change-name", "main", "Change a name", "");
  });
});

const place = (ours: string, theirs: string) => ({ place: { base: "", ours, theirs, ours_is_there: true, theirs_is_there: true } });
const draft: MergeDraft = {
  from: "staging", remote: "origin", into: "feat/user-change-name", ours: "a", theirs: "b", decisions: [], explained: [],
  files: [{ path: "a.ts", is_whole: false, parts: [{ same: "top\n" }, place("mine 1\n", "other 1\n"), { same: "middle\n" }, place("mine 2\n", "other 2\n")] }],
};

describe("A merge that does not fit", () => {
  it("leads to the settings when there is no command to try it with, also when one was typed and not saved", async () => {
    commands.gitNow.mockResolvedValue(now());
    commands.gitLook.mockResolvedValue(look);
    const pick = "ours" as const;
    commands.mergeDraft.mockResolvedValue({ ...draft, decisions: [0, 1].map((number) => ({ path: "a.ts", number, pick })) });
    commands.mergeCheck.mockResolvedValue([]);
    const show = async () => {
      renderWithProviders(<CodeScreen project={project} />);
      await userEvent.click(await screen.findByRole("button", { name: "Try it with my checks" }));
    };
    await show();
    expect(await screen.findByRole("link", { name: "Add them in Settings" })).toHaveAttribute("href", "/p/p1/settings");
    cleanup();
    usePlanning.setState({ settingDrafts: { "p1/checks": { test: "own", test_line: "make test" } } });
    await show();
    expect(await screen.findByText(/not saved yet/)).toBeVisible();
    expect(screen.getByRole("link", { name: "Save them in Settings" })).toBeVisible();
    usePlanning.setState({ settingDrafts: {} });
  });

  it("is decided place by place, and merged only after that and a second click", async () => {
    commands.gitNow.mockResolvedValue(now());
    commands.gitGet.mockResolvedValue(null);
    commands.mergeDraft.mockResolvedValue(draft);
    commands.mergeExplain.mockResolvedValue({ ...draft, explained: [{ place: 1, ours_wanted: "Counts.", theirs_wanted: "Rounds.", text: "both 2\n", why: "Both fit.", is_sure: false }] });
    renderWithProviders(<CodeScreen project={project} />);
    const first = await screen.findByRole("region", { name: "Place 1 of 2, in a.ts" });
    const second = screen.getByRole("region", { name: "Place 2 of 2, in a.ts" });
    expect(screen.getByRole("button", { name: "Finish the merge" })).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(within(first).getByRole("radio", { name: "Take what origin/staging has" }));
    await userEvent.click(screen.getByRole("button", { name: "Let Claude Code explain it" }));
    expect(await within(second).findByText("Rounds.")).toBeVisible();
    // An explanation decides nothing.
    expect(within(second).getByText("Not decided")).toBeVisible();
    await userEvent.click(within(second).getByRole("radio", { name: "Take what Claude Code suggests" }));
    expect(commands.mergeDecide).toHaveBeenLastCalledWith("p1", [
      { path: "a.ts", number: 0, pick: "theirs" },
      { path: "a.ts", number: 1, pick: { own: "both 2\n" } },
    ]);
    // Lines of one's own count as soon as they are typed.
    await userEvent.click(within(first).getByRole("radio", { name: "Write it myself" }));
    await userEvent.type(within(first).getByLabelText("These lines will stand there"), "x");
    expect(commands.mergeDecide).toHaveBeenLastCalledWith("p1", expect.arrayContaining([{ path: "a.ts", number: 0, pick: { own: "mine 1\nx" } }]));
    await waitFor(() => expect(screen.getByRole("button", { name: "Finish the merge" })).not.toHaveAttribute("aria-disabled", "true"));
    await userEvent.click(screen.getByRole("button", { name: "Finish the merge" }));
    expect(commands.mergeFinish).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Merge it now" }));
    expect(commands.mergeFinish).toHaveBeenCalledWith("p1");
  });

  it("is not ended past a request that waits for it", async () => {
    commands.gitNow.mockResolvedValue(now());
    commands.mergeDraft.mockResolvedValue(draft);
    commands.walkList.mockResolvedValue([{ walk: { id: "w1", project_id: "p1", merge: { from: "staging", into: "feat/user-change-name" }, steps: [{ kind: "prepare", state: "done" }, { kind: "test", state: "needs_you" }, { kind: "land", state: "waiting" }] } }]);
    renderWithProviders(<CodeScreen project={project} />);
    expect(await screen.findByRole("link", { name: "Go back to the request" })).toHaveAttribute("href", "/p/p1/request/w1");
    expect(screen.queryByRole("button", { name: "Finish the merge" })).not.toBeInTheDocument();
  });

  it("can be undone after a second click, and the newest commits come after one", async () => {
    commands.gitNow.mockResolvedValue(now({ undoable_merge: "m1", incoming: 2 }));
    commands.gitGet.mockResolvedValue(null);
    renderWithProviders(<CodeScreen project={project} />);
    await userEvent.click(await screen.findByRole("button", { name: "Undo the merge" }));
    expect(commands.gitUndoMerge).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Go back to before the merge" }));
    expect(commands.gitUndoMerge).toHaveBeenCalledWith("p1", "m1", null);
    await take("More for git", /^Get 2 commits/);
    expect(commands.gitGet).toHaveBeenCalledWith("p1", null, null, false);
  });
});

describe("What is not committed", () => {
  it("commits only the files that are ticked, as they were shown", async () => {
    commands.gitNow.mockResolvedValue(now({ changed: 2, next: "look" }));
    commands.gitCommit.mockResolvedValue("c1");
    renderWithProviders(<CodeScreen project={project} />);
    expect(await screen.findByText("two")).toBeVisible();
    await userEvent.click(screen.getByRole("checkbox", { name: "Commit dev.json" }));
    const button = screen.getByRole("button", { name: "Commit 1 file" });
    await userEvent.click(button);
    expect(commands.gitCommit).not.toHaveBeenCalled();
    await userEvent.type(screen.getByLabelText("Message"), "feat: two");
    await userEvent.click(button);
    expect(commands.gitCommit).toHaveBeenCalledWith("p1", ["a.ts"], "feat: two", "s1", []);
  });

  describe("with new files that may hold secrets", () => {
    const fresh = (path: string, may_hold_secrets: boolean) => ({ path, is_new: true, is_deleted: false, is_repository: false, may_hold_secrets });
    const patchOf = (path: string, text: string) => `diff --git a/${path} b/${path}\nnew file mode 100644\n--- /dev/null\n+++ b/${path}\n@@ -0,0 +1 @@\n+${text}\n`;
    const withSecrets = (text = "one"): GitLook => ({
      ...look,
      files: [look.files[0]!, fresh("conf/app.json", false), fresh("conf/server.key", true), fresh("keys/.env", true)],
      patch: look.patch + patchOf("conf/app.json", "{}") + patchOf("conf/server.key", text) + patchOf("keys/.env", "A=1"),
    });
    const tick = (name: string) => screen.getByRole("checkbox", { name });
    const open = async () => {
      const view = renderWithProviders(<CodeScreen project={project} />);
      expect(await screen.findByRole("button", { name: /^Commit \d/ })).toBeVisible();
      return view;
    };
    beforeEach(() => {
      useCode.setState({ desks: {}, taken: {} });
      commands.gitNow.mockResolvedValue(now({ changed: 4, next: "look" }));
      commands.gitCommit.mockResolvedValue("c1");
      commands.gitLook.mockResolvedValue(withSecrets());
    });

    it("does not tick them, and says why", async () => {
      await open();
      expect(tick("Commit conf/server.key")).not.toBeChecked();
      expect(tick("Commit conf/server.key")).toHaveAccessibleDescription("May hold secrets");
      expect(tick("Commit keys/.env")).not.toBeChecked();
      expect(tick("Commit conf/app.json")).toBeChecked();
      expect(tick("Commit conf/app.json")).not.toHaveAccessibleDescription();
      expect(screen.getAllByText("May hold secrets")).toHaveLength(2);
      expect(screen.queryByText(/After a push/)).toBeNull();
      await userEvent.type(screen.getByLabelText("Message"), "feat: two");
      await userEvent.click(screen.getByRole("button", { name: "Commit 2 files" }));
      expect(commands.gitCommit).toHaveBeenCalledWith("p1", ["a.ts", "conf/app.json"], "feat: two", "s1", []);
    });

    it("does not take one with its folder, and lets go of it with its folder", async () => {
      await open();
      const folder = tick("Commit all in conf") as HTMLInputElement;
      expect(folder.indeterminate).toBe(true);
      // Nothing else is in it, so there is nothing to tick at once.
      expect(screen.queryByRole("checkbox", { name: "Commit all in keys" })).toBeNull();
      await userEvent.click(folder);
      expect(tick("Commit conf/app.json")).not.toBeChecked();
      await userEvent.click(folder);
      expect(tick("Commit conf/app.json")).toBeChecked();
      expect(tick("Commit conf/server.key")).not.toBeChecked();
      await userEvent.click(tick("Commit conf/server.key"));
      expect(folder.indeterminate).toBe(false);
      await userEvent.click(folder);
      expect(tick("Commit conf/server.key")).not.toBeChecked();
    });

    it("commits one that the user ticks, after it said what that means", async () => {
      await open();
      await userEvent.click(tick("Commit conf/server.key"));
      expect(screen.getByText("conf/server.key may hold secrets. After a push nobody can take it back.")).toBeVisible();
      await userEvent.click(tick("Commit keys/.env"));
      expect(screen.getByText("conf/server.key and keys/.env may hold secrets. After a push nobody can take them back.")).toBeVisible();
      await userEvent.click(tick("Commit keys/.env"));
      await userEvent.type(screen.getByLabelText("Message"), "feat: two");
      await userEvent.click(screen.getByRole("button", { name: "Commit 3 files" }));
      expect(commands.gitCommit).toHaveBeenCalledWith("p1", ["a.ts", "conf/app.json", "conf/server.key"], "feat: two", "s1", ["conf/server.key"]);
      // The next file with this name is another decision.
      await waitFor(() => expect(tick("Commit conf/server.key")).not.toBeChecked());
    });

    it("says at the button that some stay out, for who does not see them in a long list", async () => {
      await open();
      expect(screen.getByText("2 new files that may hold secrets stay out.")).toBeVisible();
      await userEvent.click(tick("Commit keys/.env"));
      expect(screen.getByText("1 new file that may hold secrets stays out.")).toBeVisible();
      await userEvent.click(tick("Commit conf/server.key"));
      expect(screen.queryByText(/out\.$/)).toBeNull();
    });

    it("asks again when git does not show what is in the file now", async () => {
      const binary = { ...look, files: [fresh("store.p12", true)], patch: "diff --git a/store.p12 b/store.p12\nnew file mode 100644\nindex 000..111\nBinary files /dev/null and b/store.p12 differ\n" };
      commands.gitLook.mockResolvedValue(binary);
      const { unmount } = await open();
      await userEvent.click(tick("Commit store.p12"));
      expect(tick("Commit store.p12")).toBeChecked();
      unmount();
      commands.gitLook.mockResolvedValue({ ...binary, patch: binary.patch.replace("111", "222"), stamp: "s2" });
      await open();
      await waitFor(() => expect(tick("Commit store.p12")).not.toBeChecked());
    });

    it("asks again when something else is in the file, and keeps no tick on the disk", async () => {
      const { unmount } = await open();
      await userEvent.click(tick("Commit conf/server.key"));
      expect(localStorage.getItem("lodestone.code") ?? "").not.toContain("server.key");
      unmount();
      const again = await open();
      expect(tick("Commit conf/server.key")).toBeChecked();
      again.unmount();
      commands.gitLook.mockResolvedValue({ ...withSecrets("two"), stamp: "s2" });
      await open();
      await waitFor(() => expect(tick("Commit conf/server.key")).not.toBeChecked());
    });
  });
});
