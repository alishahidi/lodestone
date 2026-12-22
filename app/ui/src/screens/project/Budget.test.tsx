import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LimitRow } from "@/bindings";
import { aProject, aProjectBudget } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Budget, strictest } from "./Budget";

const mocks = vi.hoisted(() => ({ budgetProject: vi.fn(), budgetSetLimit: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

/** The band above the chart. While the budget loads, that is a status too. */
const near = async () => (await screen.findByText(/of the monthly project budget/)).closest<HTMLElement>(".band")!;
const show = () => renderWithProviders(<Budget project={aProject("p1", "w1", "billing-api")} />);

describe("Project budget", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.budgetSetLimit.mockResolvedValue(null);
  });

  it("says nothing above the chart while no limit is near", async () => {
    mocks.budgetProject.mockResolvedValue(aProjectBudget(69, "open"));
    show();
    expect(await screen.findByRole("region", { name: "billing-api tokens per day" })).toBeInTheDocument();
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getByText("Strictest, applies").closest("li")).toHaveTextContent("This project");
  });

  it("says what a near limit does, and raises it", async () => {
    mocks.budgetProject.mockResolvedValue(aProjectBudget(71, "warn"));
    show();
    const band = await near();
    expect(band).toHaveTextContent("71% of the monthly project budget");
    expect(band).toHaveTextContent("New runs use the next cheaper model, if there is one. They pause at 90%.");
    await userEvent.click(within(band).getByRole("button", { name: "Raise the limit" }));
    const input = screen.getByLabelText("Tokens");
    await userEvent.clear(input);
    await userEvent.type(input, "200k{Enter}");
    expect(mocks.budgetSetLimit).toHaveBeenCalledWith("project", "p1", 200_000);
  });

  it("does not promise a cheaper model when that is switched off, or when nothing starts", async () => {
    const budget = aProjectBudget(71, "warn");
    mocks.budgetProject.mockResolvedValue({ ...budget, rules: { ...budget.rules, step_down: false } });
    const { unmount } = show();
    expect(await near()).toHaveTextContent("New runs pause at 90%.");
    unmount();
    mocks.budgetProject.mockResolvedValue(aProjectBudget(93, "pause"));
    show();
    expect(await near()).toHaveTextContent("Nothing new starts.");
  });

  it("lists the most expensive tasks, and marks what was not planned", async () => {
    mocks.budgetProject.mockResolvedValue(aProjectBudget(10, "open"));
    show();
    const tasks = within(await screen.findByRole("region", { name: "Most expensive tasks" })).getAllByRole("link");
    expect(tasks[0]).toHaveAttribute("href", "/p/p1/board?task=t1");
    expect(tasks[0]).toHaveTextContent("BIL-1Task 1far over its estimate90k");
    expect(tasks[1]).not.toHaveTextContent("estimate");
  });

  it("does not take the limit of one task for the strictest one of the project", () => {
    const row = (scope: LimitRow["scope"], percent: number): LimitRow => ({
      scope,
      used: percent,
      limit: { scope, used: percent, limit: 100, percent, level: "open" },
    });
    const rows = [row("daily", 20), row("project", 40), row("task", 95), { scope: "workspace" as const, used: 5 }];
    expect(strictest(rows)?.scope).toBe("project");
    expect(strictest([{ scope: "daily", used: 5 }])).toBeUndefined();
  });
});
