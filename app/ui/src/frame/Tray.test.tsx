import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { WorkNow } from "@/bindings";
import { aBudget, aTask, aWorkspace } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Tray } from "./Tray";

const mocks = vi.hoisted(() => ({ workspaceList: vi.fn(), workNow: vi.fn(), budgetToday: vi.fn(), walkOpen: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const { rules } = aBudget();
const item = (n: number, change: Parameters<typeof aTask>[1]) => ({ task: aTask(n, change), project: "billing-api", run: null, over_estimate: false, reviews: [], unread: [], pausing: false, cancelling: false, circles: null });
const nothing: WorkNow = { running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] };
const ask = { id: "a1", run_id: "r1", task_id: "t9", task_key: "MOB-3", project_id: "p2", project: "mobile", workspace_id: "w2", tool: "Bash", what: "docker ps", why: "", asked_at: Date.now() - 240_000, until: 0 };
const works: Record<string, WorkNow> = {
  w1: {
    ...nothing,
    plans: [{ id: "p1", name: "billing-api", since: 5 }],
    needs_you: [item(2, { status: "needs_human", status_reason: "Tests: 1 failed", updated_at: 9 })],
    commits: [item(1, { status: "done", title: "Add `Money`", updated_at: 99 })],
  },
  w2: { ...nothing, asks: [ask] },
};
const show = () => renderWithProviders(<Tray workspaceId="w1" />, { path: "*" });
const texts = () => within(screen.getByRole("dialog")).getAllByRole("link").map((l) => l.textContent);

describe("Notification tray", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    localStorage.clear();
    mocks.workspaceList.mockResolvedValue([aWorkspace("w1", "Acme"), aWorkspace("w2", "Side")]);
    mocks.workNow.mockImplementation(async (id: string) => works[id]);
    mocks.walkOpen.mockResolvedValue([]);
    mocks.budgetToday.mockResolvedValue({ used: 1, limit: null, rules });
  });

  it("tells of all workspaces, first what waits for the user", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Notifications, 4 new" }));
    const said = texts();
    expect(said).toHaveLength(4);
    expect(said[0]).toMatch(/MOB-3 asks to run docker ps.*Side, mobile, 4 min ago/);
    expect(said[1]).toContain("BIL-2 needs you: Tests: 1 failed");
    expect(said[2]).toContain("A plan waits for your approval");
    expect(said[3]).toContain("BIL-1 is done: Add Money");
    expect(screen.getByRole("link", { name: /MOB-3/ })).toHaveAttribute("href", "/p/p2/board?task=t9");
  });

  it("tells of a talk that waits for the user, and not of one that works", async () => {
    const view = (id: string, state: string) => ({ walk: { id, project_id: "p1", request: `Merge ${id}`, state, steps: [], talk: [], updated_at: 5 }, verdict: null, why: [] });
    mocks.walkOpen.mockImplementation(async (id: string) => (id === "w1" ? [view("staging", "needs_you"), view("main", "running")] : []));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Notifications, 5 new" }));
    expect(screen.getByRole("link", { name: /This waits for you: Merge staging/ })).toHaveAttribute("href", "/p/p1/request/staging");
    expect(screen.queryByText(/Merge main/)).toBeNull();
  });

  it("remembers what was read, and shows a new state of the same task as new", async () => {
    const { unmount } = show();
    await userEvent.click(await screen.findByRole("button", { name: "Notifications, 4 new" }));
    await userEvent.click(screen.getByRole("link", { name: /BIL-1 is done/ }));
    expect(screen.queryByRole("dialog")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Notifications, 3 new" }));
    await userEvent.click(screen.getByRole("button", { name: "Mark all read" }));
    expect(screen.getByRole("button", { name: "Notifications" })).toBeInTheDocument();
    unmount();
    mocks.workNow.mockImplementation(async (id: string) =>
      id === "w1" ? { ...works.w1, needs_you: [item(2, { status: "failed", updated_at: 10 })] } : works.w2);
    show();
    expect(await screen.findByRole("button", { name: "Notifications, 1 new" })).toBeInTheDocument();
  });

  it("does not forget what was read of a workspace that is still being read", async () => {
    const { unmount } = show();
    await userEvent.click(await screen.findByRole("button", { name: "Notifications, 4 new" }));
    await userEvent.click(screen.getByRole("button", { name: "Mark all read" }));
    unmount();
    let answer: (work: WorkNow) => void = () => {};
    mocks.workNow.mockImplementation((id: string) => (id === "w1" ? Promise.resolve({ ...works.w1, plans: [{ id: "p1", name: "billing-api", since: 6 }] }) : new Promise((r) => (answer = r))));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Notifications, 1 new" }));
    await userEvent.click(screen.getByRole("button", { name: "Mark all read" }));
    answer(works.w2!);
    expect(await screen.findByRole("link", { name: /MOB-3/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /new$/ })).toBeNull();
  });

  it("asks for the user only when something waits, not for finished work", async () => {
    const { unmount } = show();
    expect(await screen.findByRole("button", { name: "Notifications, 4 new" })).toHaveTextContent("needs human");
    unmount();
    mocks.workNow.mockImplementation(async (id: string) => (id === "w1" ? { ...nothing, commits: works.w1!.commits } : nothing));
    show();
    expect(await screen.findByRole("button", { name: "Notifications, 1 new" })).toHaveTextContent("done");
  });

  it("says when today's budget is nearly used, and when a workspace cannot be read", async () => {
    mocks.budgetToday.mockResolvedValue({ used: 75, limit: { scope: "daily", used: 75, limit: 100, percent: 75, level: "warn" }, rules });
    mocks.workNow.mockImplementation((id: string) => (id === "w1" ? Promise.resolve(nothing) : Promise.reject({ code: "db", message: "The database is locked.", details: null })));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Notifications, 1 new" }));
    expect(await screen.findByText("75% of today's budget is used")).toBeVisible();
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not read everything");
  });

  it("says what will be here when there is nothing", async () => {
    mocks.workNow.mockResolvedValue(nothing);
    show();
    await userEvent.click(screen.getByRole("button", { name: "Notifications" }));
    expect(screen.getByText(/show up here/)).toBeVisible();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("button", { name: "Notifications" })).toHaveFocus();
  });

  it("keeps what was read while the workspaces are still on their way", async () => {
    const { unmount } = show();
    await userEvent.click(await screen.findByRole("button", { name: "Notifications, 4 new" }));
    await userEvent.click(screen.getByRole("button", { name: "Mark all read" }));
    unmount();
    let answer: (all: unknown[]) => void = () => {};
    mocks.workspaceList.mockImplementation(() => new Promise((r) => (answer = r)));
    mocks.budgetToday.mockResolvedValue({ used: 75, limit: { scope: "daily", used: 75, limit: 100, percent: 75, level: "warn" }, rules });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Notifications, 1 new" }));
    await userEvent.click(screen.getByRole("button", { name: "Mark all read" }));
    answer([aWorkspace("w1", "Acme"), aWorkspace("w2", "Side")]);
    expect(await screen.findByRole("link", { name: /MOB-3/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /new$/ })).toBeNull();
  });

  it("says that it reads, and not that there is nothing", async () => {
    mocks.workNow.mockImplementation(() => new Promise(() => {}));
    show();
    await userEvent.click(screen.getByRole("button", { name: "Notifications" }));
    expect(await screen.findByText("Loading what happened")).toBeInTheDocument();
    expect(screen.queryByText(/show up here/)).toBeNull();
  });
});
