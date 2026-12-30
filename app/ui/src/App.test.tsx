import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, configure, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, events } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { App, startPath } from "./App";
import { SEEN_KEY } from "./frame/Early";

// The whole app starts slower than one screen, more so while other test files run.
configure({ asyncUtilTimeout: 4000 });
vi.setConfig({ testTimeout: 15_000 });

describe("startPath", () => {
  it("reopens the last workspace", () => {
    expect(startPath(["a", "b"], "b")).toBe("/w/b");
  });
  it("falls back to the first workspace when the last one is gone", () => {
    expect(startPath(["a", "b"], "deleted")).toBe("/w/a");
    expect(startPath(["a"], null)).toBe("/w/a");
  });
  it("without workspaces, opens Setup, which leads to a first project", () => {
    expect(startPath([], "a")).toBe("/setup");
  });
});

// The whole app on the browser mock: what the user sees after each change.
describe("App", () => {
  beforeEach(() => {
    localStorage.clear();
    localStorage.setItem(SEEN_KEY, "1");
    document.documentElement.className = "dark";
    installMockIpc();
  });
  afterEach(async () => {
    // The app stops listening while its backend is still there.
    cleanup();
    await act(async () => {});
    clearMocks();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  function open(path: string) {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <MemoryRouter initialEntries={[path]}>
          <App />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  }
  const sidebar = () => within(screen.getByRole("navigation", { name: "Main" }));

  it("opens the workspace without waiting for the tool check", async () => {
    vi.spyOn(commands, "healthCheck").mockReturnValue(new Promise(() => undefined));
    open("/");
    expect(await screen.findByRole("heading", { name: "This waits for you" })).toBeInTheDocument();
  });

  it("opens an added project and lists it in the sidebar", async () => {
    open("/w/ws0001/projects");
    await userEvent.click(await screen.findByRole("button", { name: "Add project" }));
    await userEvent.type(screen.getByLabelText("Folder"), "/srv/ledger");
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Add project" }));
    expect(await screen.findByRole("heading", { name: "ledger" })).toBeInTheDocument();
    await waitFor(() => expect(sidebar().getByRole("combobox", { name: "Project" })).toHaveTextContent("ledger"));
  });

  it("shows a workspace's new name everywhere after a rename", async () => {
    localStorage.setItem("lodestone.lastWorkspace", "ws0001");
    open("/workspaces");
    await userEvent.click(await screen.findByRole("button", { name: "Rename Acme Platform" }));
    await userEvent.type(screen.getByLabelText("Name"), " 2{Enter}");
    expect(await within(await screen.findByRole("table")).findByRole("link", { name: "Acme Platform 2" })).toBeInTheDocument();
    expect(sidebar().getByRole("button", { name: /Workspace: Acme Platform 2\./ })).toBeInTheDocument();
  });

  it("opens the place of a notification that was clicked, and no other", async () => {
    open("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await act(() => events.openPlace.emit({ path: "/p/pr0004/settings" }));
    expect(screen.getByRole("heading", { name: "Settings", level: 1 })).toBeInTheDocument();
    await act(() => events.openPlace.emit({ path: "/w/ws0001/live" }));
    expect(await screen.findByRole("heading", { name: "Live" })).toBeInTheDocument();
  });

  it("removes a deleted workspace from the list", async () => {
    open("/workspaces");
    await userEvent.click(await screen.findByRole("button", { name: "Delete Side projects" }));
    await userEvent.type(screen.getByLabelText("Type Side projects to confirm"), "Side projects{Enter}");
    // The list is hidden from this query while the dialog is open.
    expect(await screen.findByRole("link", { name: "Acme Platform" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Side projects" })).toBeNull();
  });

  it("goes home after deleting a project, and never lists it again", async () => {
    open("/p/pr0004/settings");
    await waitFor(() => expect(sidebar().getByRole("combobox", { name: "Project" })).toHaveTextContent("billing-api"));
    await userEvent.click(await screen.findByRole("button", { name: "Delete project" }));
    // Home opens at once, so a list that was not refreshed before would still show the project.
    vi.spyOn(commands, "workspaceGet").mockResolvedValue(await commands.workspaceGet("ws0001"));
    await userEvent.type(screen.getByLabelText("Type billing-api to confirm"), "billing-api{Enter}");
    await waitFor(() => expect(sidebar().getByRole("combobox", { name: "Project" })).not.toHaveTextContent("billing-api"));
    await userEvent.click(sidebar().getByRole("combobox", { name: "Project" }));
    expect(screen.queryByRole("option", { name: "billing-api" })).toBeNull();
  });

  it("checks Claude Code again after its path changed", async () => {
    window.history.replaceState(null, "", "?mock=setup");
    clearMocks();
    installMockIpc();
    window.history.replaceState(null, "", "?");
    open("/settings");
    expect(await within(screen.getByRole("contentinfo")).findByText("Claude Code not found")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Check" })).toBeEnabled());
    await userEvent.type(screen.getByLabelText("Path to claude"), "/opt/tools/bin/claude{Enter}");
    expect(await within(screen.getByRole("contentinfo")).findByText("Claude Code 2.1 · ready")).toBeInTheDocument();
  });

  it("applies the theme the user picks", async () => {
    open("/settings");
    await userEvent.click(await screen.findByRole("button", { name: "Light" }));
    await waitFor(() => expect(document.documentElement).toHaveClass("light"));
    expect(document.documentElement).not.toHaveClass("dark");
    await userEvent.click(screen.getByRole("button", { name: "Dark" }));
    await waitFor(() => expect(document.documentElement).toHaveClass("dark"));
    expect(document.documentElement).not.toHaveClass("light");
  });

  it("follows the computer's theme while it is set to System", async () => {
    let light = false;
    const listeners = new Set<() => void>();
    vi.stubGlobal("matchMedia", (query: string) => ({
      get matches() {
        return query.includes("light") && light;
      },
      addEventListener: (_: string, f: () => void) => listeners.add(f),
      removeEventListener: (_: string, f: () => void) => listeners.delete(f),
    }));
    open("/settings");
    const theme = within(await screen.findByRole("group", { name: "Theme" }));
    await userEvent.click(theme.getByRole("button", { name: "System" }));
    await waitFor(() => expect(theme.getByRole("button", { name: "System" })).toHaveAttribute("aria-pressed", "true"));
    expect(document.documentElement).toHaveClass("dark");
    light = true;
    act(() => listeners.forEach((f) => f()));
    expect(document.documentElement).toHaveClass("light");

    await userEvent.click(screen.getByRole("button", { name: "Dark" }));
    await waitFor(() => expect(document.documentElement).toHaveClass("dark"));
    act(() => listeners.forEach((f) => f()));
    expect(document.documentElement).toHaveClass("dark");
  });
});
