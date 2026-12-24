import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { aProject, aSummary } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { filterProjects, ProjectsScreen } from "./ProjectsScreen";

const mocks = vi.hoisted(() => ({ projectList: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks }));

const billing = aSummary(
  { ...aProject("p1", "w1", "billing-api", "running"), stack_hint: "Java" },
  { last_activity: 10, weighted_tokens: 5 },
);
const web = aSummary(aProject("p2", "w1", "web-app", "paused"), { last_activity: 20, weighted_tokens: 9 });
const mobile = aSummary(aProject("p3", "w1", "mobile", "draft"), { weighted_tokens: 7 });
const all = [billing, web, mobile];

describe("filterProjects", () => {
  const names = (filter: Partial<Parameters<typeof filterProjects>[1]>) =>
    filterProjects(all, { text: "", status: "all", order: "active", ...filter }).map((s) => s.project.name);

  it("orders by activity, name or tokens", () => {
    expect(names({})).toEqual(["web-app", "billing-api", "mobile"]);
    expect(names({ order: "name" })).toEqual(["billing-api", "mobile", "web-app"]);
    expect(names({ order: "tokens" })).toEqual(["web-app", "mobile", "billing-api"]);
  });

  it("matches name, stack and status", () => {
    expect(names({ text: " JAVA " })).toEqual(["billing-api"]);
    expect(names({ status: "paused" })).toEqual(["web-app"]);
  });
});

describe("ProjectsScreen", () => {
  it("filters as the user types and says when nothing matches", async () => {
    mocks.projectList.mockResolvedValue(all);
    renderWithProviders(<ProjectsScreen />, { route: "/w/w1/projects", path: "/w/:ws/projects" });
    expect(await screen.findByText("3 projects")).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText("Filter projects"), "web");
    expect(screen.getByRole("status")).toHaveTextContent("1 of 3 projects");
    expect(screen.queryByRole("link", { name: "mobile" })).toBeNull();
    await userEvent.type(screen.getByLabelText("Filter projects"), "zzz");
    expect(screen.getByText("No project matches that filter.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Show all" }));
    expect(screen.getByRole("status")).toHaveTextContent("3 projects");
    expect(screen.getByLabelText("Filter projects")).toHaveValue("");
  });

  it("takes the filter from the address, and ignores what is no filter", async () => {
    mocks.projectList.mockResolvedValue(all);
    renderWithProviders(<ProjectsScreen />, { route: "/w/w1/projects?status=paused&order=nothing", path: "/w/:ws/projects" });
    expect(await screen.findByText("1 of 3 projects")).toBeInTheDocument();
    expect(screen.getByLabelText("Status")).toHaveTextContent("paused");
    expect(screen.getByLabelText("Sort")).toHaveTextContent("Last active");
  });
});
