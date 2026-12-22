import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { HealthReport, Project, ProjectStatus, ProjectSummary, Workspace } from "@/bindings";
import { readLastWorkspace } from "@/lib/lastWorkspace";
import { AppFrame } from "./AppFrame";
import { healthLine } from "./Sidebar";

const mocks = vi.hoisted(() => ({
  workspaceList: vi.fn(),
  projectList: vi.fn(),
  projectGet: vi.fn(),
  healthCheck: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks }));

const ws = (id: string, name: string): Workspace => ({
  id,
  name,
  description: "",
  default_settings: {},
  created_at: 0,
  updated_at: 0,
});

const project = (id: string, workspace_id: string, name: string, status: ProjectStatus): Project => ({
  id,
  workspace_id,
  name,
  root_path: `/code/acme/${name}`,
  stack_hint: "",
  status,
  settings: {} as Project["settings"],
  created_at: 0,
  updated_at: 0,
});

const summary = (p: Project): ProjectSummary => ({
  project: p,
  tasks_total: 0,
  tasks_done: 0,
  usage: { input_tokens: 0, output_tokens: 0, cache_read_tokens: 0, cache_write_tokens: 0, cost_usd: null },
  weighted_tokens: 0,
  last_activity: null,
});

const healthy: HealthReport = {
  claude: { found: true, path: "/usr/bin/claude", version: "2.1.0", problem: null },
  claude_auth: null,
  git: { found: true, path: "/usr/bin/git", version: "2.53.0", problem: null },
  claude_override: null,
  ready: true,
  os: "linux",
};

const billing = project("p1", "w1", "billing-api", "running");
const mobile = project("p2", "w1", "mobile", "planning");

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
    mocks.workspaceList.mockResolvedValue([ws("w1", "Acme Platform"), ws("w2", "Side projects")]);
    mocks.projectList.mockResolvedValue([summary(billing), summary(mobile)]);
    mocks.projectGet.mockResolvedValue(billing);
    mocks.healthCheck.mockResolvedValue(healthy);
  });

  it("shows the workspace, its built sections and its projects with status words", async () => {
    renderAt("/w/w1");
    const nav = screen.getByRole("navigation", { name: "Main" });
    expect(await within(nav).findByText("Acme Platform")).toBeInTheDocument();
    expect(within(nav).getByRole("link", { name: "Home" })).toHaveAttribute("aria-current", "page");
    expect(within(nav).queryByRole("link", { name: "Live" })).toBeNull();

    const billingLink = await within(nav).findByRole("link", { name: /billing-api/ });
    expect(billingLink).toHaveAttribute("href", "/p/p1");
    expect(billingLink).toHaveTextContent("running");
    expect(within(nav).getByRole("link", { name: /mobile/ })).toHaveTextContent("planning");
    expect(mocks.projectList).toHaveBeenCalledWith("w1");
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

  it("switches workspace from the menu", async () => {
    renderAt("/w/w1");
    await userEvent.click(await screen.findByRole("button", { name: /Switch workspace/ }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Side projects" }));
    expect(await screen.findByText("home screen")).toBeInTheDocument();
    await waitFor(() => expect(readLastWorkspace()).toBe("w2"));
  });

  it("keeps unbuilt controls disabled", async () => {
    renderAt("/w/w1");
    expect(screen.getByRole("button", { name: /Search or run/ })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Pause all" })).toBeDisabled();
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
    expect(healthLine(healthy)).toEqual({ status: "done", text: "Claude Code 2.1.0 · ready" });
    expect(healthLine({ ...healthy, ready: false })).toEqual({
      status: "failed",
      text: "Claude Code 2.1.0 · setup needed",
    });
    expect(healthLine({ ...healthy, claude: { ...healthy.claude, found: false } }).text).toBe("Claude Code not found");
  });
});
