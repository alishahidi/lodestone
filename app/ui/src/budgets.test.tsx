// What is typed while budgets change, and words that promised too much.
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement } from "react";
import { MemoryRouter, Route, Routes } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BudgetRules, LimitRow, LimitUse } from "@/bindings";
import { TopBar } from "@/frame/TopBar";
import { qk } from "@/queries/keys";
import { useUpdateProject } from "@/queries/hooks";
import { BudgetScreen } from "@/screens/budget/BudgetScreen";
import { HomeScreen } from "@/screens/HomeScreen";
import { Board } from "@/screens/project/board/Board";
import { Budget } from "@/screens/project/Budget";
import { PlanBudget } from "@/screens/project/plan/PlanBudget";
import { aBudget, aProject, aProjectBudget, aSummary, aTask, aWorkspace } from "@/test/data";

const mocks = vi.hoisted(() => ({
  budgetWorkspace: vi.fn(), budgetProject: vi.fn(), budgetToday: vi.fn(), budgetCheck: vi.fn(),
  budgetSetLimit: vi.fn(), budgetSetRules: vi.fn(), workspaceList: vi.fn(), workspaceGet: vi.fn(),
  projectList: vi.fn(), workNow: vi.fn(), taskBoard: vi.fn(), projectUpdate: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks, events: {}, tauriEvents: { dragEnter: { listen: () => Promise.resolve(() => undefined) }, dragLeave: { listen: () => Promise.resolve(() => undefined) }, dragDrop: { listen: () => Promise.resolve(() => undefined) } } }));

let client: QueryClient;
/** The rules as the backend has them. */
let rules = aBudget().rules;
const keep = (r: BudgetRules) => void (rules = r);
const show = (ui: ReactElement, route = "/", path = "/") =>
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[route]}><Routes><Route path={path} element={ui} /></Routes></MemoryRouter>
    </QueryClientProvider>,
  );
/** What the timer does every 15 seconds. */
const refresh = () => act(() => client.invalidateQueries({ queryKey: qk.budget }));
const budgetScreen = () => show(<BudgetScreen />, "/w/w1/budget", "/w/:ws/budget");
const limitOf = (scope: LimitUse["scope"], percent: number, level: LimitUse["level"] = "open"): LimitUse => ({ scope, used: percent * 1000, limit: 100_000, percent, level });

beforeEach(() => {
  vi.resetAllMocks();
  client = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } });
  mocks.workspaceList.mockResolvedValue([aWorkspace("w1", "Acme")]);
  mocks.workspaceGet.mockResolvedValue(aWorkspace("w1", "Acme"));
  rules = aBudget().rules;
  mocks.budgetWorkspace.mockImplementation(async () => aBudget({ rules }));
  mocks.budgetToday.mockImplementation(async () => ({ used: 0, limit: null, rules }));
  mocks.workNow.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
  mocks.budgetSetLimit.mockResolvedValue(null);
  mocks.budgetSetRules.mockImplementation(async (r) => (keep(r), null));
});

describe("limit dialog", () => {
  it("S1 saves what was typed for the limit it was opened for, also when another one becomes the strictest", async () => {
    const before = aProjectBudget(75, "warn");
    mocks.budgetProject.mockResolvedValue(before);
    show(<Budget project={aProject("p1", "w1", "billing-api")} />);
    await userEvent.click(await screen.findByRole("button", { name: "Raise the limit" }));
    const input = screen.getByLabelText("Tokens");
    await userEvent.clear(input);
    await userEvent.type(input, "200k");
    // Another project works on: now the day is used more than this project.
    const daily: LimitRow = { scope: "daily", used: 80_000, limit: limitOf("daily", 80, "warn") };
    mocks.budgetProject.mockResolvedValue({ ...before, limits: [daily, ...before.limits.slice(1)] });
    await refresh();
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(mocks.budgetSetLimit).toHaveBeenCalledWith("project", "p1", 200_000);
  });

  it("S2 opens the limit of the project that was clicked when two have the same name", async () => {
    const base = aBudget();
    const twin = (scope_id: string, used: number): LimitRow => ({ scope: "project", scope_id, name: "api", used, limit: null });
    mocks.budgetWorkspace.mockResolvedValue({ ...base, limits: [...base.limits.slice(0, 2), twin("p1", 1000), twin("p2", 2000)] });
    budgetScreen();
    const buttons = await screen.findAllByRole("button", { name: "Set the limit: api, monthly" });
    await userEvent.click(buttons[1]!);
    await userEvent.type(screen.getByLabelText("Tokens"), "400k");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(mocks.budgetSetLimit).toHaveBeenCalledWith("project", "p2", 400_000);
  });

  it("M1 stays open when another task becomes the largest one", async () => {
    const base = aBudget();
    const largest = (name: string, percent: number): LimitRow => ({ scope: "task", scope_id: "p1", name, used: percent * 1000, limit: limitOf("task", percent) });
    mocks.budgetWorkspace.mockResolvedValue({ ...base, limits: [...base.limits, largest("BIL-31", 40)] });
    budgetScreen();
    await userEvent.click(await screen.findByRole("button", { name: "Change the limit: Largest task, BIL-31" }));
    await userEvent.clear(screen.getByLabelText("Tokens"));
    await userEvent.type(screen.getByLabelText("Tokens"), "300k");
    mocks.budgetWorkspace.mockResolvedValue({ ...base, limits: [...base.limits, largest("BIL-32", 41)] });
    await refresh();
    expect(await screen.findByText("Largest task, BIL-32")).toBeInTheDocument();
    expect(screen.getByLabelText("Tokens")).toHaveValue("300k");
  });

  it("M1b stays open when the limit is no longer near (raise from the band)", async () => {
    mocks.budgetProject.mockResolvedValue(aProjectBudget(75, "warn"));
    show(<Budget project={aProject("p1", "w1", "billing-api")} />);
    await userEvent.click(await screen.findByRole("button", { name: "Raise the limit" }));
    await userEvent.type(screen.getByLabelText("Tokens"), "0");
    mocks.budgetProject.mockResolvedValue(aProjectBudget(1, "open")); // the month ended
    await refresh();
    await waitFor(() => expect(screen.queryByText(/of the monthly project budget/)).toBeNull());
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("s1 shows the same percentage as the backend", async () => {
    const base = aBudget();
    mocks.budgetWorkspace.mockResolvedValue({ ...base, limits: [{ scope: "daily", used: 290_000, limit: null }, ...base.limits.slice(1)] });
    budgetScreen();
    await userEvent.click(await screen.findByRole("button", { name: "Set the limit: Today" }));
    await userEvent.type(screen.getByLabelText("Tokens"), "1M");
    expect(screen.getByLabelText("Tokens")).toHaveAccessibleDescription(/29% of that/);
  });
});

describe("thresholds", () => {
  it("S3 keeps what is typed in one field while another one is saved", async () => {
    let saved!: (v: null) => void;
    mocks.budgetSetRules.mockImplementationOnce((r) => new Promise((done) => (saved = () => (keep(r), done(null)))));
    budgetScreen();
    const warn = await screen.findByLabelText("Warn at");
    await userEvent.clear(warn);
    await userEvent.type(warn, "60{Tab}");
    const pause = screen.getByLabelText("Pause at");
    await userEvent.clear(pause);
    await userEvent.type(pause, "8");
    mocks.budgetWorkspace.mockResolvedValue(aBudget({ rules: { warn_pct: 60, pause_pct: 90, stop_pct: 100, step_down: true } }));
    await act(async () => saved(null));
    await waitFor(() => expect(warn).toHaveValue("60%"));
    expect(pause).toHaveValue("8");
  });

  it("S3b a threshold saved after the switch does not switch it back", async () => {
    budgetScreen();
    let saved!: (v: null) => void;
    mocks.budgetSetRules.mockImplementationOnce((r) => new Promise((done) => (saved = () => (keep(r), done(null)))));
    await userEvent.click(await screen.findByRole("button", { name: /Step down/ }));
    const warn = screen.getByLabelText("Warn at");
    await userEvent.clear(warn);
    await userEvent.type(warn, "60{Enter}");
    await act(async () => saved(null));
    const both = { warn_pct: 60, pause_pct: 90, stop_pct: 100, step_down: false };
    await waitFor(() => expect(mocks.budgetSetRules).toHaveBeenLastCalledWith(both));
  });

  it("M4 one click turns the switch, also when it takes the focus from a changed field", async () => {
    let saved!: (v: null) => void;
    mocks.budgetSetRules.mockImplementationOnce((r) => new Promise((done) => (saved = () => (keep(r), done(null)))));
    budgetScreen();
    const warn = await screen.findByLabelText("Warn at");
    await userEvent.clear(warn);
    await userEvent.type(warn, "60");
    await userEvent.click(screen.getByRole("button", { name: /Step down/ }));
    await act(async () => saved(null));
    const both = { warn_pct: 60, pause_pct: 90, stop_pct: 100, step_down: false };
    await waitFor(() => expect(mocks.budgetSetRules).toHaveBeenLastCalledWith(both));
  });

  it("M2 a value that was refused keeps its reason when the switch is used", async () => {
    // The backend's own rule.
    mocks.budgetSetRules.mockImplementation((r: { warn_pct: number; pause_pct: number }) =>
      r.warn_pct > r.pause_pct ? Promise.reject({ code: "invalid", message: "Warn comes first, then pause, then stop." }) : Promise.resolve((keep(r as BudgetRules), null)),
    );
    budgetScreen();
    const warn = await screen.findByLabelText("Warn at");
    await userEvent.clear(warn);
    await userEvent.type(warn, "95{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("Warn comes first");
    act(() => screen.getByRole("button", { name: /Step down/ }).focus());
    await screen.findByRole("alert");
    await userEvent.keyboard(" ");
    await waitFor(() => expect(mocks.budgetSetRules).toHaveBeenLastCalledWith(expect.objectContaining({ step_down: false })));
    await act(async () => {});
    // The field still says 95, which is not saved.
    expect(warn).toHaveValue("95");
    expect(screen.queryByRole("alert")).toHaveTextContent("Warn comes first");
  });

  it("M3 an error is tied to its field", async () => {
    budgetScreen();
    const warn = await screen.findByLabelText("Warn at");
    await userEvent.clear(warn);
    await userEvent.type(warn, "lots{Enter}");
    expect(warn).toHaveAccessibleDescription(/from 1 to 100/);
  });
});

describe("words", () => {
  const roadmap = { token_estimate: 40_000, milestones: [{ title: "M", goal: "", tasks: [{ token_estimate: 40_000 }] }] } as never;

  it("W1 does not say over the budget at 90 percent", async () => {
    const { limits, rules } = aProjectBudget(50, "open");
    mocks.budgetCheck.mockResolvedValue({ planned: 0, limits, rules, warnings: [{ scope: "project", percent: 90, tasks: 1 }] });
    show(<PlanBudget project={aProject("p1", "w1", "billing-api")} roadmap={roadmap} />);
    const list = await screen.findByRole("list", { name: "Budget warnings" });
    expect(list).toHaveTextContent("to 90% of its 100k");
    expect(list).not.toHaveTextContent("Over the project budget");
  });

  it("W2 does not promise tokens that cannot be used (94% used, runs pause at 90%)", async () => {
    const { limits, rules } = aProjectBudget(94, "pause");
    mocks.budgetCheck.mockResolvedValue({ planned: 0, limits, rules, warnings: [] });
    show(<PlanBudget project={aProject("p1", "w1", "billing-api")} roadmap={roadmap} />);
    expect((await screen.findByText("Left in this project")).parentElement).not.toHaveTextContent("6k");
  });

  it("W3 Home says that Today is everywhere when there are more workspaces", async () => {
    mocks.workspaceList.mockResolvedValue([aWorkspace("w1", "Acme"), aWorkspace("w2", "Side")]);
    mocks.projectList.mockResolvedValue([aSummary(aProject("p1", "w1", "billing-api"))]);
    show(<HomeScreen />, "/w/w1", "/w/:ws");
    const box = await screen.findByRole("region", { name: "Budget" });
    await within(box).findByText(/150k/); // the whole computer; the workspace used 100k
    expect(box).toHaveTextContent(/Today, everywhere/);
  });
});

describe("rest", () => {
  it("writes the same number in the same way everywhere", async () => {
    const base = aBudget();
    mocks.budgetWorkspace.mockResolvedValue({ ...base, today: 27_580, limits: [{ ...base.limits[0]!, used: 27_580, limit: null }] });
    budgetScreen();
    expect(await screen.findByText(/^27\.5k tokens today/)).toBeInTheDocument();
    expect(screen.getByRole("region", { name: /^Limits/ })).toHaveTextContent("27.5k");
  });

  it("R1 the top bar does not show an empty gauge when the budget cannot be read", async () => {
    mocks.budgetToday.mockRejectedValue({ code: "storage", message: "locked" });
    show(<TopBar workspaceId="w1" isFinding={false} />);
    await waitFor(() => expect(mocks.budgetToday).toHaveBeenCalled());
    await act(async () => {});
    expect(screen.queryByRole("meter", { name: "Daily budget used" })).toBeNull();
  });

  it("R2 a meter is not above its own maximum", async () => {
    mocks.budgetToday.mockResolvedValue({ used: 250_000, limit: limitOf("daily", 250, "stop"), rules: aBudget().rules });
    show(<TopBar workspaceId="w1" isFinding={false} />);
    await screen.findByText("250%");
    const meter = screen.getByRole("meter");
    expect(Number(meter.getAttribute("aria-valuenow"))).toBeLessThanOrEqual(Number(meter.getAttribute("aria-valuemax")));
  });

  it("R4 marks a finished task too", async () => {
    mocks.taskBoard.mockResolvedValue({ milestones: [{ id: "m1", title: "M", order: 0, project_id: "p1", goal: "", branch: "b", status: "todo", created_at: 0, updated_at: 0 }], tasks: [aTask(1, { status: "done" })], over_estimate: ["t1"] });
    show(<Board project={aProject("p1", "w1", "billing-api")} />);
    await screen.findByText("BIL-1");
    expect(screen.getByText("Far over its estimate")).toBeInTheDocument();
  });

  it("R5 the budget has the new name after a project is renamed", async () => {
    mocks.projectUpdate.mockResolvedValue(aProject("p1", "w1", "renamed"));
    function Rename() {
      const update = useUpdateProject();
      return <button onClick={() => update.mutate({ id: "p1", name: "renamed", stackHint: "", keyPrefix: "BIL" })}>rename</button>;
    }
    show(<><Rename /><BudgetScreen /></>, "/w/w1/budget", "/w/:ws/budget");
    await screen.findByText("billing-api, monthly");
    mocks.budgetWorkspace.mockClear();
    fireEvent.click(screen.getByText("rename"));
    await waitFor(() => expect(mocks.projectUpdate).toHaveBeenCalled());
    await act(async () => {});
    expect(mocks.budgetWorkspace).toHaveBeenCalled();
  });

  it("R6 says why the check before approval failed, and offers to try again", async () => {
    mocks.budgetCheck.mockRejectedValue({ code: "storage", message: "The database is locked." });
    show(<PlanBudget project={aProject("p1", "w1", "billing-api")} roadmap={{ token_estimate: 1, milestones: [] } as never} />);
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("The database is locked.");
  });
});
