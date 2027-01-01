import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AtWork, ProposalDraft } from "@/bindings";
import { renderWithProviders } from "@/test/render";
import { useInboxStore } from "@/stores/inbox";
import { useLibraryDrafts, type ItemDraft } from "@/stores/library";
import { CloseQuestion } from "./CloseQuestion";

const h = vi.hoisted(() => ({
  commands: { closeShown: vi.fn(), closeWork: vi.fn(), closeAnswer: vi.fn(), closeHolds: vi.fn() },
  hear: null as null | ((e: { payload: { at_work: unknown } }) => void),
}));
vi.mock("@/bindings", () => ({
  commands: h.commands,
  events: {
    inboxProgress: { listen: vi.fn() },
    closeAsked: {
      listen: (f: typeof h.hear) => {
        h.hear = f;
        return Promise.resolve(() => (h.hear = null));
      },
    },
  },
}));

const three: AtWork = { count: 3, what: "2 tasks and a plan are being worked on." };
const ask = (at_work: AtWork) => act(async () => h.hear?.({ payload: { at_work } }));
const nothing: AtWork = { count: 0, what: "" };
const button = (name: string) => screen.getByRole("button", { name });

describe("CloseQuestion", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    h.commands.closeShown.mockResolvedValue(null);
    h.commands.closeWork.mockResolvedValue(three);
    h.commands.closeAnswer.mockReturnValue(new Promise(() => {}));
    h.commands.closeHolds.mockResolvedValue(null);
    useInboxStore.setState({ drafts: {}, wishes: {}, edits: {}, begun: {} });
    useLibraryDrafts.setState({ drafts: {} });
    localStorage.clear();
    renderWithProviders(<CloseQuestion />);
  });

  it("says what runs, and tells the backend that it is there", async () => {
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(h.commands.closeShown).not.toHaveBeenCalled();
    await ask(three);
    expect(screen.getByRole("dialog", { name: "Close Lodestone?" })).toHaveTextContent("2 tasks and a plan are being worked on. Stop them, or stay open?");
    expect(button("Stay open")).toHaveFocus();
    expect(h.commands.closeShown).toHaveBeenCalledTimes(1);
  });

  it("goes away with Esc and with the button, and comes back at the next try", async () => {
    await ask(three);
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    await ask({ count: 1, what: "A task is being worked on." });
    expect(screen.getByRole("dialog")).toHaveTextContent("A task is being worked on. Stop it, or stay open?");
    await userEvent.click(button("Stay open"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(h.commands.closeAnswer).not.toHaveBeenCalled();
  });

  it("stays as it is when the user wants to close again, and says again that it is there", async () => {
    await ask(three);
    button("Stop and close").focus();
    await ask(three);
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    expect(button("Stop and close")).toHaveFocus();
    expect(h.commands.closeShown).toHaveBeenCalledTimes(2);
  });

  it("says that it stops, and cannot be sent away then", async () => {
    await ask(three);
    await userEvent.click(button("Stop and close"));
    expect(h.commands.closeAnswer).toHaveBeenCalledWith("stop");
    expect(screen.getByRole("dialog", { name: "Closing Lodestone" })).toHaveTextContent("Everything is being stopped.");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(button("Stop and close"));
    await userEvent.click(button("Stay open"));
    expect(screen.getByRole("dialog", { name: "Closing Lodestone" })).toBeInTheDocument();
    expect(h.commands.closeAnswer).toHaveBeenCalledTimes(1);
  });

  it("can be answered again when the answer did not arrive", async () => {
    h.commands.closeAnswer.mockRejectedValueOnce({ code: "storage", message: "database is locked", details: null });
    await ask(three);
    await userEvent.click(button("Stop and close"));
    expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
    await userEvent.click(button("Stop and close"));
    expect(h.commands.closeAnswer).toHaveBeenCalledTimes(2);
  });

  it("does not go away when everything has ended, and closes then without stopping anything", async () => {
    await ask(three);
    h.commands.closeWork.mockResolvedValue({ count: 0, what: "" });
    expect(await screen.findByRole("dialog", { name: "Everything is finished" }, { timeout: 3000 })).toBeInTheDocument();
    expect(button("Stay open")).toHaveFocus();
    await userEvent.click(button("Close"));
    expect(h.commands.closeAnswer).toHaveBeenCalledWith("close");
  });

  it("asks again when something began meanwhile", async () => {
    h.commands.closeWork.mockResolvedValue({ count: 0, what: "" });
    await ask({ count: 0, what: "" });
    await userEvent.click(button("Close"));
    const plan = { count: 1, what: "A plan is being worked on." };
    h.commands.closeWork.mockResolvedValue(plan);
    await ask(plan);
    await waitFor(() => expect(screen.getByRole("dialog")).toHaveTextContent("A plan is being worked on."));
    await userEvent.click(button("Stop and close"));
    expect(h.commands.closeAnswer).toHaveBeenLastCalledWith("stop");
  });

  it("warns before words are lost that are on no disk, and says nothing when the boxes are empty", async () => {
    expect(h.commands.closeHolds).not.toHaveBeenCalled();
    act(() => useInboxStore.getState().write("w1", { text: "a pasted key" }));
    act(() => useInboxStore.getState().write("w1", { text: "a pasted key, and more" }));
    expect(h.commands.closeHolds.mock.calls).toEqual([[true]]);
    h.commands.closeWork.mockResolvedValue(nothing);
    await ask(nothing);
    expect(screen.getByRole("dialog", { name: "Close and lose what you typed?" })).toHaveTextContent("What you typed in the Inbox is not sent or saved.");
    expect(button("Stay")).toHaveFocus();
    await userEvent.click(button("Stay"));
    expect(h.commands.closeAnswer).not.toHaveBeenCalled();
    await ask(nothing);
    await userEvent.click(button("Close and lose it"));
    expect(h.commands.closeAnswer).toHaveBeenCalledWith("close");
    act(() => useInboxStore.getState().write("w1", { text: "  " }));
    expect(h.commands.closeHolds).toHaveBeenLastCalledWith(false);
    expect(JSON.stringify({ ...localStorage })).not.toContain("a pasted key");
  });

  it("names every place, also while something runs", async () => {
    const body = { kind: "mcp_server", server: { type: "stdio", command: "x", args: [], env: {} } } as unknown as ItemDraft["body"];
    act(() => useInboxStore.getState().setWish("w1", "Shorter"));
    act(() => useLibraryDrafts.getState().write("w1:new-mcp_server", { name: "a", usedBy: null, body, itemId: null, version: 0 }));
    await ask(three);
    expect(screen.getByRole("dialog", { name: "Close Lodestone?" })).toHaveTextContent("What you typed in the box of the Library and an item of the Library is not sent or saved, and is lost when you close.");
  });

  it("does not warn about a proposal that was only opened, or a rule, which is on the disk", () => {
    const draft = { title: "a" } as unknown as ProposalDraft;
    const rule = { kind: "rule", paths: [], priority: 0, text: "Half a rule" } as ItemDraft["body"];
    act(() => useInboxStore.getState().setEdit("p1", draft));
    act(() => useLibraryDrafts.getState().write("w1:new-rule", { name: "a", usedBy: null, body: rule, itemId: null, version: 0 }));
    expect(h.commands.closeHolds).not.toHaveBeenCalled();
    act(() => useInboxStore.getState().setEdit("p1", { ...draft, title: "b" }));
    expect(h.commands.closeHolds).toHaveBeenLastCalledWith(true);
    act(() => useInboxStore.getState().setEdit("p1", undefined));
    expect(h.commands.closeHolds).toHaveBeenLastCalledWith(false);
  });
});
