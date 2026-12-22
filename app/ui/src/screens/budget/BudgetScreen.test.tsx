import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { aBudget, aWorkspace } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { BudgetScreen } from "./BudgetScreen";

const mocks = vi.hoisted(() => ({
  budgetWorkspace: vi.fn(),
  budgetSetLimit: vi.fn(),
  budgetSetRules: vi.fn(),
  budgetToday: vi.fn(),
  workspaceList: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const show = () => renderWithProviders(<BudgetScreen />, { route: "/w/w1/budget", path: "/w/:ws/budget" });

describe("Budget", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.workspaceList.mockResolvedValue([aWorkspace("w1", "Acme"), aWorkspace("w2", "Side")]);
    mocks.budgetWorkspace.mockResolvedValue(aBudget());
    mocks.budgetToday.mockResolvedValue({ used: 0, limit: null, rules: aBudget().rules });
    mocks.budgetSetLimit.mockResolvedValue(null);
    mocks.budgetSetRules.mockResolvedValue(null);
  });

  it("shows today, and what cache reads count as", async () => {
    show();
    expect(await screen.findByText("100k tokens today, about $0.80")).toBeInTheDocument();
    expect(screen.getByText("reads, counted as 50k")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "By project" }));
    expect(screen.getByText("billing-api 100k")).toBeInTheDocument();
  });

  it("sets a limit from what was typed", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Set the limit: billing-api, monthly" }));
    const dialog = screen.getByRole("dialog");
    const save = within(dialog).getByRole("button", { name: "Save" });
    const input = within(dialog).getByLabelText("Tokens");
    await userEvent.type(input, "1,5M");
    expect(save).toBeDisabled();
    await userEvent.clear(input);
    await userEvent.type(input, "0.4M");
    expect(input).toHaveAccessibleDescription("400,000 tokens. 50% of that is used so far.");
    await userEvent.click(save);
    expect(mocks.budgetSetLimit).toHaveBeenCalledWith("project", "p1", 400_000);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("removes a limit, and says when that did not work", async () => {
    const base = aBudget();
    const limit = { scope: "daily" as const, used: 150_000, limit: 2_000_000, percent: 7, level: "open" as const };
    mocks.budgetWorkspace.mockResolvedValue({ ...base, limits: base.limits.map((l, i) => (i === 0 ? { ...l, limit } : l)) });
    mocks.budgetSetLimit.mockRejectedValueOnce({ code: "storage", message: "The database is locked." });
    show();
    // The day is the whole computer's.
    await userEvent.click(await screen.findByRole("button", { name: "Change the limit: Today, everywhere" }));
    expect(screen.getByLabelText("Tokens")).toHaveValue("2M");
    await userEvent.click(screen.getByRole("button", { name: "Remove limit" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
    await userEvent.click(screen.getByRole("button", { name: "Remove limit" }));
    expect(mocks.budgetSetLimit).toHaveBeenLastCalledWith("daily", null, null);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("saves thresholds that fit together, and keeps the others on the screen", async () => {
    show();
    const warn = await screen.findByLabelText("Warn at");
    expect(warn).toHaveValue("70%");
    await userEvent.clear(warn);
    await userEvent.type(warn, "lots{Enter}");
    expect(screen.getByRole("alert")).toHaveTextContent("from 1 to 100");
    expect(mocks.budgetSetRules).not.toHaveBeenCalled();

    mocks.budgetSetRules.mockRejectedValueOnce({ code: "invalid", message: "Warn comes first, then pause, then stop." });
    await userEvent.clear(warn);
    await userEvent.type(warn, "95{Tab}");
    expect(await screen.findByRole("alert")).toHaveTextContent("Warn comes first");
    expect(warn).toHaveValue("95");
    const pause = screen.getByLabelText("Pause at");
    await userEvent.clear(pause);
    await userEvent.type(pause, "97%{Enter}");
    const rules = { warn_pct: 95, pause_pct: 97, stop_pct: 100, step_down: true };
    await waitFor(() => expect(mocks.budgetSetRules).toHaveBeenLastCalledWith(rules));
  });

  it("can keep the model near a limit", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: /Step down/ }));
    const rules = { warn_pct: 70, pause_pct: 90, stop_pct: 100, step_down: false };
    await waitFor(() => expect(mocks.budgetSetRules).toHaveBeenCalledWith(rules));
  });

  it("says when it cannot be read", async () => {
    mocks.budgetWorkspace.mockRejectedValue({ code: "storage", message: "The database is locked." });
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
  });
});
