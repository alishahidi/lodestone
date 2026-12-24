import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Project, ResearchDocument, Task, TaskDetail } from "@/bindings";
import { qk } from "@/queries/keys";
import { usePlanning } from "@/stores/planning";
import { useProject } from "@/queries/hooks";
import { aProject, aRun, aTask } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { ResearchSection } from "@/screens/project/research/ResearchView";
import { Settings } from "@/screens/project/Settings";
import { TaskDrawer } from "@/screens/project/task/TaskDrawer";
import { Result } from "@/screens/project/task/Result";
import { ApprovedStep } from "@/screens/project/plan/ApprovedStep";
import { Pane } from "@/screens/live/Pane";

const mocks = vi.hoisted((): Record<string, ReturnType<typeof vi.fn>> => ({}));
const fn = vi.hoisted(() => [
  "researchDocuments","researchSave","researchVersions","projectUpdateSettings","projectGet","taskDetail","taskDiff","runLog","taskCheckpoints","workNow","healthCheck","planApproved","projectTrustInfo","projectFoundCommands",
]);
vi.mock("@/bindings", () => { for (const n of fn) mocks[n] = vi.fn(); return { commands: mocks, events: {} }; });

const found = (change: Partial<ResearchDocument> = {}): ResearchDocument => ({
  id: "d1", path: ".lodestone/docs/research/BIL-1-rates.md", title: "Compare rates", short: "Use Acme Rates.", task_id: "t1", task_key: "BIL-1",
  document: { kind: "research", name: "BIL-1-rates.md", version: 1, content: "# Compare rates\n\nUse Acme Rates.", updated_at: 0 }, ...change,
});
const task = (change: Partial<Task> = {}) => aTask(1, { tags: ["research"], scope_paths: [], status: "done", attempts: 1, acceptance_criteria: ["It names one"], ...change });
const detail = (t: Task, words: string | null): TaskDetail => ({
  task: t, runs: [aRun("r1", { kind: "research" })], needs_elsewhere: [], blocks_elsewhere: [], branch: "lodestone/a", in_folder: false, max_attempts: 2, tokens: 0,
  over_estimate: false, asks: [], messages: [], pausing: false, cancelling: false, found: words,
});
const project = (settings = {}): Project => ({ ...aProject("p1", "w1", "billing-api"), settings });

/** A backend that keeps the settings, as the store does: the whole row is replaced. */
function Live() { const p = useProject("p1"); return p.data ? <Settings project={p.data} /> : null; }

describe("What the review of phase 15 found", () => {
  beforeEach(() => {
    for (const n of fn) mocks[n]!.mockReset();
    usePlanning.setState({ edits: {}, devServers: {} });
    mocks.researchDocuments!.mockResolvedValue([found()]);
    mocks.runLog!.mockResolvedValue({ lines: [], next: 0, cut: false, more: false });
    mocks.projectGet!.mockResolvedValue(project());
    mocks.taskCheckpoints!.mockResolvedValue([]);
    mocks.workNow!.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] });
  });

  it("two quick changes of the settings both count", async () => {
    let stored = {};
    mocks.projectGet!.mockImplementation(async () => project(stored));
    mocks.projectUpdateSettings!.mockImplementation(async (_: string, s: object) => { await new Promise((r) => setTimeout(r, 60)); stored = s; return project(s); });
    renderWithProviders(<Live />);
    await userEvent.click(await screen.findByRole("button", { name: "Look on the web" }));
    await userEvent.click(screen.getByRole("button", { name: "Design review" }));
    await act(() => new Promise((r) => setTimeout(r, 300)));
    expect(stored).toEqual({ research_web: false, design_review: false });
  });
  it("a command that was typed outlives turning pictures off and on, or another tab", async () => {
    let stored: object = { design_screenshots: true };
    mocks.projectGet!.mockImplementation(async () => project(stored));
    mocks.projectUpdateSettings!.mockImplementation(async (_: string, s: object) => { stored = s; return project(s); });
    renderWithProviders(<Live />);
    await userEvent.type(await screen.findByLabelText("Dev server command"), "npm run dev -- --port 4000");
    const sw = screen.getByRole("button", { name: "Pictures for the design review" });
    await userEvent.click(sw);
    await waitFor(() => expect(screen.queryByLabelText("Dev server command")).toBeNull());
    await userEvent.click(sw);
    expect(await screen.findByLabelText("Dev server command")).toHaveValue("npm run dev -- --port 4000");
  });
  it("pictures that cannot be taken are not just On: review off", () => {
    renderWithProviders(<Settings project={project({ design_review: false, design_screenshots: true, dev_server: "npm run dev" })} />);
    expect(document.body.textContent).toMatch(/only with the design review|design review is off|turn on the design review/i);
  });
  it("pictures on without a command says so", () => {
    renderWithProviders(<Settings project={project({ design_screenshots: true })} />);
    expect(document.body.textContent).toMatch(/no pictures|without a command|needs a command/i);
  });

  it("a skipped task does not say to mark it as done", async () => {
    const t = task({ status: "skipped" });
    mocks.taskDetail!.mockResolvedValue(detail(t, "Two services."));
    renderWithProviders(<TaskDrawer task={t} all={[t]} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("tab", { name: "Result" }));
    await screen.findByText("Two services.");
    expect(screen.queryByRole("button", { name: "Mark as done" })).toBeNull();
    expect(screen.queryByText(/Mark the task as done/)).toBeNull();
  });
  const inClient = (client: QueryClient, ui: React.ReactElement) => render(<QueryClientProvider client={client}><MemoryRouter>{ui}</MemoryRouter></QueryClientProvider>);
  it("a list that cannot be read again is not 'no result'", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    client.setQueryData(qk.research("p1"), []);
    mocks.researchDocuments!.mockRejectedValue({ code: "db", message: "The disk is full." });
    inClient(client, <Result task={task()} found={null} />);
    await waitFor(() => expect(client.getQueryState(qk.research("p1"))?.status).toBe("error"));
    expect(screen.queryByText("This task has no result.")).toBeNull();
  });
  it("while the list is read again it is not 'no result'", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    client.setQueryData(qk.research("p1"), []);
    mocks.researchDocuments!.mockReturnValue(new Promise(() => {}));
    inClient(client, <Result task={task()} found={null} />);
    expect(screen.queryByText("This task has no result.")).toBeNull();
  });
  it("with an unsaved text it does not say that later tasks read what is shown", async () => {
    usePlanning.setState({ edits: { "p1/research/d1": { text: "MINE", version: 1 } } });
    renderWithProviders(<Result task={task()} found={null} />);
    await screen.findByText("MINE");
    expect(screen.queryByText("Later tasks read it as it is here.")).toBeNull();
  });
  it("a deleted file is not 'as it is here', and the list marks unsaved text", async () => {
    mocks.researchDocuments!.mockResolvedValue([found({ title: "Research", short: "", document: { ...found().document, content: null } })]);
    renderWithProviders(<Result task={task()} found={null} />);
    await screen.findByText(/was deleted from the project/);
    expect(screen.queryByText("Later tasks read it as it is here.")).toBeNull();
  });
  it("a deleted file can be told apart in the list", async () => {
    // What the backend sends then: in_short("") gives the title "Research".
    const gone = (id: string, path: string) => found({ id, path, title: "Research", short: "", task_id: null, task_key: null, document: { ...found().document, name: path.split("/").at(-1)!, content: null } });
    mocks.researchDocuments!.mockResolvedValue([gone("a", ".lodestone/docs/research/BIL-1-rates.md"), gone("b", ".lodestone/docs/research/BIL-7-queues.md")]);
    renderWithProviders(<ResearchSection projectId="p1" />);
    const rows = await screen.findAllByRole("button");
    const names = rows.map((r) => r.textContent);
    expect(new Set(names).size).toBe(2);
  });
  it("says that the research is loading", () => {
    mocks.researchDocuments!.mockReturnValue(new Promise(() => {}));
    renderWithProviders(<ResearchSection projectId="p1" />);
    expect(screen.queryByRole("status")).not.toBeNull();
  });
  it("backticks in a title are read as in the task", async () => {
    mocks.researchDocuments!.mockResolvedValue([found({ title: "Compare `uuid` and **ulid**", short: "Use `ulid`, **always**." })]);
    renderWithProviders(<ResearchSection projectId="p1" />);
    const row = await screen.findByRole("button");
    expect(row.textContent).not.toMatch(/[`*]/);
  });

  it("cancelling research does not speak of changes", async () => {
    const t = task({ status: "in_progress" });
    mocks.taskDetail!.mockResolvedValue(detail(t, null));
    renderWithProviders(<TaskDrawer task={t} all={[t]} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancel BIL-1" }));
    const d = await screen.findByRole("dialog", { name: "Cancel BIL-1?" });
    expect(within(d).queryByText(/What it changed so far stays/)).toBeNull();
  });
  it("trying again says that a missing review alone is made again", async () => {
    const t = task({ status: "needs_human", status_reason: 'The result is there, but it was not reviewed: the budget is used. Then choose "Try again": only the review is made again. Or read the result yourself, then choose "Mark as done".' });
    mocks.taskDetail!.mockResolvedValue(detail(t, "A result."));
    renderWithProviders(<TaskDrawer task={t} all={[t]} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Say something and try again" }));
    const d = await screen.findByRole("dialog", { name: "Try BIL-1 again" });
    expect(within(d).queryByText(/It looks again and corrects its last result/)).toBeNull();
  });
  it("a plan of only research has no commits", async () => {
    mocks.healthCheck!.mockResolvedValue({ claude: { found: true } });
    mocks.planApproved!.mockResolvedValue([{ milestone: { id: "m1", title: "Find out", order: 0, project_id: "p1", goal: "", branch: "lodestone/x", status: "done", created_at: 0, updated_at: 0 }, tasks: [task()] }]);
    renderWithProviders(<ApprovedStep project={project()} draft={{ project_id: "p1", size: "small" } as never} />);
    await screen.findByText("All tasks are done");
    expect(screen.queryByText(/Look at the commits/)).toBeNull();
  });
  it("on Live there are no checkpoints and no check of the project for research", async () => {
    const t = task({ status: "in_progress" });
    renderWithProviders(<Pane asks={[]} item={{ task: t, project: "billing-api", run: null, over_estimate: false, reviews: [], unread: [], pausing: false, cancelling: false } as never} />);
    expect(screen.queryByText(/checked as it is/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Checkpoints of BIL-1" })).toBeNull();
  });
  it("a message to paused research waits until it goes on", async () => {
    const t = task({ status: "paused" });
    mocks.taskDetail!.mockResolvedValue({ ...detail(t, null), messages: [{ id: "m", task_id: "t1", text: "Also look at ECB", sent_at: 0 }] });
    renderWithProviders(<TaskDrawer task={t} all={[t]} onClose={vi.fn()} />);
    expect(await screen.findByText(/Also look at ECB/)).toBeVisible();
    expect(screen.queryByText(/Read when it has a result/)).toBeNull();
  });
  it("marking research as done that was never tried says that there is no result", async () => {
    const t = task({ status: "ready", attempts: 0 });
    mocks.taskDetail!.mockResolvedValue({ ...detail(t, null), runs: [] });
    renderWithProviders(<TaskDrawer task={t} all={[t]} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mark as done" }));
    const d = await screen.findByRole("dialog", { name: "Mark BIL-1 as done?" });
    expect(within(d).queryByText(/although the review did not accept it/)).toBeNull();
  });
});
