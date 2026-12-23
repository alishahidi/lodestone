import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Effort, ProjectReport, WorkReport } from "@/bindings";
import { weekOf } from "@/lib/week";
import { aProject } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { ProjectReports } from "./ProjectReports";
import { formatTime, projectMarkdown, workspaceMarkdown } from "./report";
import { ReportsScreen } from "./ReportsScreen";

const mocks = vi.hoisted(() => ({ reportGet: vi.fn(), workspaceList: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const effort = (minutes: number, tokens: number, cost_usd: number): Effort => ({ time: minutes * 60_000, tokens, cost_usd });
const none = effort(0, 0, 0);
const now = new Date(2026, 11, 24, 15).getTime();
const billing: ProjectReport = {
  project_id: "p1",
  name: "billing-api",
  tasks: [
    { id: "t1", key: "BIL-1", title: "Totals on the `PDF`", done_at: now, commit: "a90c3e7ffff", attempts: 2, effort: effort(14, 96_000, 0.76) },
    { id: "t2", key: "BIL-2", title: "A | B", done_at: null, commit: null, attempts: 1, effort: effort(66, 4_000, 0.24) },
  ],
  other: effort(1, 100_000, 1),
  failures: [
    { task_id: "t1", key: "BIL-1", at: now, exit_status: "success", reason: "Tests: 2 failed\nmore", status: "done" },
    { task_id: "t2", key: "BIL-2", at: now, exit_status: "max_turns", reason: "", status: "needs_human" },
  ],
};
const quiet: ProjectReport = { project_id: "p2", name: "web-app", tasks: [], other: none, failures: [] };
const answer = (...projects: ProjectReport[]): WorkReport => ({ projects, other: none });
const cells = (row: HTMLElement) => [...row.children].map((c) => c.textContent);

describe("Reports", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.workspaceList.mockResolvedValue([{ id: "w1", name: "Acme Platform", description: "", created_at: 0, updated_at: 0 }]);
  });
  const ofProject = (created_at = 0) =>
    renderWithProviders(<ProjectReports project={{ ...aProject("p1", "w1", "billing-api"), created_at }} />, { route: "/p/p1/reports", path: "/p/:id/:tab" });
  const ofWorkspace = () => renderWithProviders(<ReportsScreen />, { route: "/w/w1/reports", path: "/w/:ws/reports" });

  it("counts everything of a project once, and says what is not done", async () => {
    mocks.reportGet.mockResolvedValue(answer(billing));
    ofProject();
    const rows = within(await screen.findByRole("table")).getAllByRole("row");
    expect(rows.slice(1).map(cells)).toEqual([
      ["BIL-1", "Totals on the PDF", "a90c3e7", "2", "14 min", "96k", "$0.76"],
      ["BIL-2", "A | B(not done)", "", "1", "1 h 6 min", "4k", "$0.24"],
      ["", "Planning and other work", "", "", "1 min", "100k", "$1.00"],
      ["Total", "1 task done", "1 commit", "3", "1 h 21 min", "200k", "$2.00"],
    ]);
    const failures = within(screen.getByRole("region", { name: "Failures" })).getAllByRole("listitem");
    expect(failures[0]).toHaveTextContent(/BIL-1: Tests: 2 failed.*now: done\./);
    expect(failures[0]).not.toHaveTextContent("more");
    expect(failures[1]).toHaveTextContent(/BIL-2: The session took too many turns\..*now: needs human\./);
  });

  it("goes to the week before and back, but not before the project or after today", async () => {
    mocks.reportGet.mockResolvedValue(answer(quiet));
    const week = weekOf(Date.now());
    ofProject(week.from - 1);
    expect(await screen.findByText("Nothing was done in this week.")).toBeVisible();
    const before = screen.getByRole("button", { name: "Previous week" });
    const after = screen.getByRole("button", { name: "Next week" });
    expect(after).toHaveAttribute("aria-disabled", "true");
    expect(screen.queryByRole("button", { name: /Copy/ })).toBeNull();
    await userEvent.click(after);
    await userEvent.click(before);
    expect(mocks.reportGet).toHaveBeenLastCalledWith("w1", "p1", weekOf(week.from, -1).from, week.from);
    expect(before).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(before);
    expect(mocks.reportGet).toHaveBeenCalledTimes(2);
    await userEvent.click(after);
    expect(after).toHaveAttribute("aria-disabled", "true");
  });

  it("adds the projects of a workspace up, and leaves out those where nothing was done", async () => {
    mocks.reportGet.mockResolvedValue({ projects: [billing, quiet], other: effort(0, 50_000, 0.5) });
    ofWorkspace();
    const rows = within(await screen.findByRole("table")).getAllByRole("row");
    expect(rows.slice(1).map(cells)).toEqual([
      ["billing-api", "Totals on the PDF", "1", "1", "200k", "$2.00", "2"],
      ["Other work", "", "", "", "50k", "$0.50", ""],
      ["Total", "", "1", "1", "250k", "$2.50", "2"],
    ]);
    expect(screen.getByText(/finished/, { selector: "p" })).toHaveTextContent(
      "Claude Code finished 1 task and made 1 commit in 1 project, for 250k tokens, about $2.50. Its sessions took 1 h 21 min.",
    );
    expect(screen.getByRole("link", { name: "BIL-1" })).toHaveAttribute("href", "/w/w1/board?task=t1");
  });

  it("tries again after an error", async () => {
    mocks.reportGet.mockRejectedValueOnce({ code: "storage", message: "The database is locked.", details: null }).mockResolvedValue(answer(quiet));
    ofWorkspace();
    await userEvent.click(await screen.findByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Nothing was done in this week.")).toBeVisible();
  });
});

describe("Reports as Markdown", () => {
  it("is a table that no title can break", () => {
    const text = projectMarkdown(billing, "Week of 21 Dec", now);
    expect(text).toContain("# billing-api, Week of 21 Dec\n\n| Task | What was done |");
    expect(text).toContain("| BIL-2 | A \\| B (not done) |  | 1 | 1 h 6 min | 4k | $0.24 |");
    expect(text).toContain("| **Total** | 1 task done | 1 commit | 3 | 1 h 21 min | 200k | $2.00 |");
    expect(text).toContain("## Failures\n\n- **BIL-1**: Tests: 2 failed ");
    const widths = text.split("\n").filter((l) => l.startsWith("|")).map((l) => l.replaceAll("\\|", "").split("|").length);
    expect(new Set(widths).size).toBe(1);
  });

  it("adds up a workspace", () => {
    const text = workspaceMarkdown(answer(billing, quiet), "Acme", "Week of 21 Dec", now);
    expect(text).toContain("| billing-api | Totals on the PDF | 1 | 1 | 200k | $2.00 | 2 |");
    expect(text).not.toContain("web-app");
    expect(text).toContain("| **Total** |  | 1 | 1 | 200k | $2.00 | 2 |");
  });

  it("says times in words", () => {
    expect([0, 20_000, 840_000, 6_600_000].map(formatTime)).toEqual(["", "under 1 min", "14 min", "1 h 50 min"]);
  });

  it("writes names as they are, and rows that add up to the total", () => {
    const task = (title: string) => ({ ...billing.tasks[0]!, title });
    const other = { time: 30 * 60_000, tokens: 0, cost_usd: 0 };
    const text = projectMarkdown({ ...billing, tasks: [task("Rename `user_id` | ~~old~~ &lt;b&gt; one ` tick"), task("Join `a|b`")], other, failures: [] }, "Week", now);
    expect(text).toContain("| Rename `user_id` \\| \\~\\~old\\~\\~ \\&lt;b\\&gt; one \\` tick |");
    expect(text).toContain("| Join `a\\|b` |");
    expect(text).toMatch(/Planning and other work \| {2}\| {2}\| 30 min/);
  });
});
