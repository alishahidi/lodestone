import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { aProject, aSummary, aWorkspace } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { HomeScreen, homeSummary } from "./HomeScreen";

const mocks = vi.hoisted(() => ({ workspaceGet: vi.fn(), projectList: vi.fn(), projectCreate: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks }));

const billing = aSummary(aProject("p1", "w1", "billing-api", "running"), {
  tasks_done: 31,
  tasks_total: 48,
  weighted_tokens: 4_820_000,
});
const web = aSummary(aProject("p2", "w1", "web-app", "awaiting_approval"), { weighted_tokens: 180_000 });
const show = () => renderWithProviders(<HomeScreen />, { route: "/w/w1", path: "/w/:ws" });

describe("HomeScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.workspaceGet.mockResolvedValue(aWorkspace("w1", "Acme Platform"));
    mocks.projectList.mockResolvedValue([billing, web]);
  });

  it("lists projects as a table or as tiles, and adds up usage", async () => {
    show();
    const table = await screen.findByRole("table", { name: "Projects" });
    expect(within(table).getByRole("link", { name: "billing-api" })).toHaveAttribute("href", "/p/p1");
    expect(within(table).getByText("31/48")).toBeInTheDocument();
    expect(screen.getByText("5.00M")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Tiles" }));
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.getByRole("progressbar", { name: "billing-api, tasks done" })).toHaveAttribute("aria-valuenow", "65");
  });

  it("offers to add the first project, and sends what was typed", async () => {
    mocks.projectList.mockResolvedValue([]);
    mocks.projectCreate.mockRejectedValue({ code: "invalid", message: "Choose an existing folder for the project." });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Add a project" }));
    const submit = screen.getByRole("button", { name: "Add project" });
    expect(submit).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Folder"), "/nope");
    await userEvent.click(submit);
    expect(mocks.projectCreate).toHaveBeenCalledWith({ workspace_id: "w1", name: "", root_path: "/nope", stack_hint: "" });
    expect(await screen.findByRole("alert")).toHaveTextContent("Choose an existing folder");
  });

  it("shows a readable error", async () => {
    mocks.projectList.mockRejectedValue({ code: "storage", message: "The database is locked." });
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
  });
});

describe("homeSummary", () => {
  it("counts projects that run or wait", () => {
    expect(homeSummary([billing, web])).toBe("1 project running, 1 awaiting approval");
    expect(homeSummary([])).toBe("Nothing running");
  });
});
