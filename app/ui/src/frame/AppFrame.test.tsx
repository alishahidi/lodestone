import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { readLastWorkspace, writeLastWorkspace } from "@/lib/lastWorkspace";
import { toast } from "sonner";
import { useLater } from "@/stores/later";
import { aBudget, anAsk, aProject, aSummary, aTask, aWorkspace, healthy } from "@/test/data";
import { AppFrame } from "./AppFrame";
import { healthLine } from "./Sidebar";

const mocks = vi.hoisted(() => ({
  workspaceList: vi.fn(),
  projectList: vi.fn(),
  projectGet: vi.fn(),
  healthCheck: vi.fn(),
  workNow: vi.fn(),
  inboxList: vi.fn(),
  messageList: vi.fn(),
  budgetToday: vi.fn(),
  workAll: vi.fn(),
  workPauseAll: vi.fn(),
  workResumeAll: vi.fn(),
}));
vi.mock("sonner", () => ({ toast: { error: vi.fn(), success: vi.fn(), warning: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands: mocks }));

const { rules } = aBudget();
const billing = aProject("p1", "w1", "billing-api", "running");
const mobile = aProject("p2", "w1", "mobile", "planning");

function renderAt(path: string) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route element={<AppFrame />}>
            <Route path="w/:ws" element={<p>home screen</p>} />
            <Route path="p/:id/:tab?" element={<p>project screen</p>} />
            <Route path="workspaces" element={<p>workspaces screen</p>} />
            <Route path="settings" element={<p>settings screen</p>} />
            <Route path="setup" element={<p>setup screen</p>} />
          </Route>
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe("AppFrame", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    localStorage.clear();
    mocks.workspaceList.mockResolvedValue([aWorkspace("w1", "Acme Platform"), aWorkspace("w2", "Side projects")]);
    mocks.projectList.mockResolvedValue([aSummary(billing), aSummary(mobile)]);
    mocks.projectGet.mockResolvedValue(billing);
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.budgetToday.mockResolvedValue({ used: 1_240_000, limit: null, rules });
    mocks.workAll.mockResolvedValue({ running: 0, paused: 0 });
    mocks.inboxList.mockResolvedValue([{ dropped: { state: "to_review" }, reading: false }, { dropped: { state: "done" }, reading: false }]);
    mocks.messageList.mockResolvedValue([]);
    mocks.workNow.mockResolvedValue({ running: [{}, {}], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] });
  });

  it("shows the workspace, its built sections and its projects with status words", async () => {
    renderAt("/w/w1");
    const nav = screen.getByRole("navigation", { name: "Main" });
    expect(await within(nav).findByText("Acme Platform")).toBeInTheDocument();
    expect(within(nav).getByRole("link", { name: "Home" })).toHaveAttribute("aria-current", "page");
    expect(await within(nav).findByRole("link", { name: /^Projects\s*2$/ })).toHaveAttribute("href", "/w/w1/projects");
    expect(await within(nav).findByRole("link", { name: /^Live\s*2$/ })).toHaveAttribute("href", "/w/w1/live");
    // What is done does not count.
    expect(await within(nav).findByRole("link", { name: /^Inbox\s*1$/ })).toHaveAttribute("href", "/w/w1/inbox");
    expect(screen.getByRole("link", { name: "2 running" })).toHaveAttribute("href", "/w/w1/live");

    const billingLink = await within(nav).findByRole("link", { name: /billing-api/ });
    expect(billingLink).toHaveAttribute("href", "/p/p1");
    expect(billingLink).toHaveTextContent("running");
    expect(within(nav).getByRole("link", { name: /mobile/ })).toHaveTextContent("planning");
    expect(mocks.projectList).toHaveBeenCalledWith("w1");
  });

  it("counts what needs the user, of the workspace and of each project", async () => {
    const plan = { project_id: "p1", project: "billing-api", branch: "lodestone/rates", since: 5, is_seen: true, request_id: null };
    const task = aTask(9, { status: "needs_human" });
    mocks.workNow.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [{ task }], commits: [], ended: [], finished: [plan], asks: [anAsk()] });
    renderAt("/w/w1");
    const live = await screen.findByRole("link", { name: /^Live\s*3 things need you$/ });
    expect(live).toHaveAttribute("title", "Live, 3 things need you");
    expect(await screen.findByRole("link", { name: /billing-api\s*3 things need you$/ })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /mobile/ })).not.toHaveTextContent("need");
    expect(screen.getByText("3 things need you: BIL-1, BIL-9, billing-api")).toHaveAttribute("role", "status");
    act(() => useLater.getState().sayLater("p1 lodestone/rates 5"));
    expect(await screen.findByRole("link", { name: /^Live\s*2 things need you$/ })).toBeInTheDocument();
    act(() => useLater.setState({ plans: [] }));
  });

  it("counts what waits in the Inbox, with the messages between projects", async () => {
    mocks.messageList.mockResolvedValue(["held", "waiting", "read", "dismissed", "taken_back"].map((state) => ({ state })));
    renderAt("/w/w1");
    expect(await screen.findByRole("link", { name: /^Inbox\s*3$/ })).toBeInTheDocument();
  });

  it("pauses everything that runs, and goes on with it", async () => {
    mocks.workAll.mockResolvedValue({ running: 2, paused: 0 });
    mocks.workPauseAll.mockImplementation(async () => {
      mocks.workAll.mockResolvedValue({ running: 0, paused: 2 });
      return null;
    });
    mocks.workResumeAll.mockImplementation(async () => {
      mocks.workAll.mockResolvedValue({ running: 2, paused: 0 });
      return null;
    });
    renderAt("/w/w1");
    const pause = await screen.findByRole("button", { name: "Pause all" });
    await waitFor(() => expect(pause).toHaveAttribute("aria-disabled", "false"));
    expect(pause).toHaveAttribute("title", "2 projects run, in all workspaces. Each task finishes its step first.");
    await userEvent.click(pause);
    const resume = await screen.findByRole("button", { name: "Resume all" });
    expect(mocks.workPauseAll).toHaveBeenCalledOnce();
    expect(resume).toHaveFocus();
    await userEvent.click(resume);
    expect(await screen.findByRole("button", { name: "Pause all" })).toHaveFocus();
    expect(mocks.workResumeAll).toHaveBeenCalledOnce();
  });

  it("can still pause tasks that run in a project that is paused already", async () => {
    // "Pause project" lets its tasks finish, so tasks can run while no project does.
    mocks.workAll.mockResolvedValue({ running: 0, paused: 0 });
    renderAt("/w/w1");
    expect(await screen.findByRole("link", { name: "2 running" })).toBeInTheDocument();
    const pause = screen.getByRole("button", { name: "Pause all" });
    expect(pause).not.toHaveAttribute("title", "Nothing is running");
    expect(pause).toHaveAttribute("aria-disabled", "false");
  });

  it("goes on with nothing while Claude Code is missing", async () => {
    mocks.workAll.mockResolvedValue({ running: 0, paused: 2 });
    mocks.workNow.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] });
    mocks.healthCheck.mockResolvedValue({ ...healthy, ready: false, claude: { ...healthy.claude, found: false } });
    renderAt("/w/w1");
    const resume = await screen.findByRole("button", { name: "Resume all" });
    await waitFor(() => expect(resume).toHaveAttribute("title", "Claude Code is not found"));
    expect(resume).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(resume);
    expect(mocks.workResumeAll).not.toHaveBeenCalled();
  });

  it.each([
    ["Pause all", "Not everything was paused", { running: 2, paused: 0 }, mocks.workPauseAll],
    ["Resume all", "Not everything goes on", { running: 0, paused: 2 }, mocks.workResumeAll],
  ])("says why %s did not work", async (name, words, all, command) => {
    mocks.workAll.mockResolvedValue(all);
    mocks.workNow.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] });
    command.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    renderAt("/w/w1");
    const button = await screen.findByRole("button", { name });
    await waitFor(() => expect(button).toHaveAttribute("aria-disabled", "false"));
    await userEvent.click(button);
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith(words, { description: "The database is locked." }));
  });

  it("builds the breadcrumb from the route", async () => {
    renderAt("/p/p1/board");
    const crumb = screen.getByRole("navigation", { name: "Breadcrumb" });
    expect(await within(crumb).findByRole("link", { name: "Acme Platform" })).toHaveAttribute("href", "/workspaces");
    expect(await within(crumb).findByRole("link", { name: "billing-api" })).toHaveAttribute("href", "/p/p1");
    expect(within(crumb).getByText("Board")).toHaveAttribute("aria-current", "page");
  });

  it("remembers the open project's workspace and keeps it on app pages", async () => {
    const { unmount } = renderAt("/p/p1");
    await waitFor(() => expect(readLastWorkspace()).toBe("w1"));
    unmount();

    renderAt("/settings");
    const nav = screen.getByRole("navigation", { name: "Main" });
    expect(await within(nav).findByText("Acme Platform")).toBeInTheDocument();
    expect(within(nav).getByRole("link", { name: "Home" })).toHaveAttribute("href", "/w/w1");
  });

  it("forgets a remembered workspace that was deleted", async () => {
    writeLastWorkspace("gone");
    renderAt("/workspaces");
    const nav = screen.getByRole("navigation", { name: "Main" });
    await waitFor(() => expect(within(nav).queryByRole("link", { name: "Home" })).toBeNull());
  });

  it("switches workspace from the menu", async () => {
    renderAt("/w/w1");
    await userEvent.click(await screen.findByRole("button", { name: /Switch workspace/ }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Side projects" }));
    expect(await screen.findByText("home screen")).toBeInTheDocument();
    await waitFor(() => expect(readLastWorkspace()).toBe("w2"));
  });

  it("collapses to a strip of icons, keeps every name, and remembers the choice", async () => {
    const { unmount } = renderAt("/w/w1");
    const nav = screen.getByRole("navigation", { name: "Main" });
    expect(nav).not.toHaveClass("mini");
    await userEvent.click(within(nav).getByRole("button", { name: "Collapse" }));
    expect(nav).toHaveClass("mini");
    expect(within(nav).getByRole("button", { name: "Expand" })).toHaveAttribute("aria-expanded", "false");
    expect(within(nav).getByRole("link", { name: "Home" })).toHaveAttribute("title", "Home");
    expect(await within(nav).findByRole("link", { name: /billing-api/ })).toHaveTextContent("running");
    unmount();

    renderAt("/w/w1");
    const reopened = screen.getByRole("navigation", { name: "Main" });
    expect(reopened).toHaveClass("mini");
    await userEvent.click(within(reopened).getByRole("button", { name: "Lodestone, expand sidebar" }));
    expect(reopened).not.toHaveClass("mini");
  });

  it("shows how much of the daily budget is used, and opens the budget", async () => {
    const { unmount } = renderAt("/w/w1");
    expect(await screen.findByText("no budget")).toBeInTheDocument();
    unmount();
    const limit = { scope: "daily", used: 1_240_000, limit: 1_500_000, percent: 82, level: "warn" };
    mocks.budgetToday.mockResolvedValue({ used: 1_240_000, limit, rules });
    renderAt("/w/w1");
    const link = await screen.findByRole("link", { name: /82%/ });
    expect(link).toHaveAttribute("href", "/w/w1/budget");
    expect(link).toHaveAttribute("title", "1.24M of 1.50M tokens today");
    expect(screen.getByRole("meter", { name: "Daily budget used" })).toHaveAttribute("aria-valuenow", "82");
  });

  it("has nothing to pause while nothing runs", async () => {
    renderAt("/w/w1");
    expect(screen.getByRole("button", { name: "Pause all" })).toHaveAttribute("aria-disabled", "true");
  });

  it("shows the offline band when Claude Code is missing, but not on Setup", async () => {
    mocks.healthCheck.mockResolvedValue({ ...healthy, ready: false, claude: { ...healthy.claude, found: false } });
    const { unmount } = renderAt("/w/w1");
    expect(await screen.findByRole("link", { name: "Open Setup" })).toHaveAttribute("href", "/setup");
    unmount();

    renderAt("/setup");
    expect(await screen.findAllByText("Claude Code not found")).toHaveLength(1); // the sidebar's health line only
    expect(screen.queryByRole("link", { name: "Open Setup" })).toBeNull();
  });
});

describe("healthLine", () => {
  it("says what is wrong in words", () => {
    expect(healthLine(undefined)).toEqual({ status: "todo", text: "Checking Claude Code" });
    expect(healthLine(healthy)).toEqual({ status: "done", text: "Claude Code 2.1 · ready" });
    expect(healthLine({ ...healthy, ready: false })).toEqual({
      status: "failed",
      text: "Claude Code 2.1 · setup needed",
    });
    expect(healthLine({ ...healthy, claude: { ...healthy.claude, found: false } }).text).toBe("Claude Code not found");
  });
});
