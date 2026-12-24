import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Activity, PlanDraft } from "@/bindings";
import { usePlanning } from "@/stores/planning";
import { aProject, aSummary, healthy, missing } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { ProjectScreen } from "./ProjectScreen";

const mocks = vi.hoisted(() => ({
  workNow: vi.fn(),
  attachList: vi.fn(),
  planAnswerOwn: vi.fn(),
  projectFilesLike: vi.fn(),
  healthCheck: vi.fn(),
  projectGet: vi.fn(),
  projectList: vi.fn(),
  activityList: vi.fn(),
  planGet: vi.fn(),
  planSizeRequest: vi.fn(),
  planSetSize: vi.fn(),
  planCancel: vi.fn(),
  planAskQuestions: vi.fn(),
  planRunNow: vi.fn(),
  planApproved: vi.fn(),
  planAnswer: vi.fn(),
}));
type TryListener = (e: { payload: { project_id: string; attempt: number; activity: Activity } }) => void;
const tries = vi.hoisted(() => ({ listeners: [] as TryListener[] }));
vi.mock("@/bindings", () => ({
  commands: mocks,
  tauriEvents: { dragEnter: { listen: () => Promise.resolve(() => undefined) }, dragLeave: { listen: () => Promise.resolve(() => undefined) }, dragDrop: { listen: () => Promise.resolve(() => undefined) } },
  events: { planProgress: { listen: (l: TryListener) => Promise.resolve(tries.listeners.push(l)) } },
}));

const billing = aProject("p1", "w1", "billing-api", "draft");
const draft: PlanDraft = {
  project_id: "p1",
  request: "Bill in many currencies",
  answer: {
    size: "large",
    reasons: ["Needs a schema change", "Changes a shared contract"],
    tags: ["db"],
    token_estimates: { small: 60_000, medium: 600_000, large: 3_100_000 },
  },
  size: "large",
  created_at: 0,
  updated_at: 0,
};
const asked = (...answers: (string | null)[]): PlanDraft => ({
  ...draft,
  questions: [
    { asked: { question: "When is the rate fixed?", options: ["On issue", "On payment"], default_option: "On issue" }, answer: answers[0] },
    { asked: { question: "Convert old invoices?", options: ["No", "Yes"], default_option: "No" }, answer: answers[1] },
  ],
});
const show = (tab = "plan") => renderWithProviders(<ProjectScreen />, { route: `/p/p1/${tab}`, path: "/p/:id/:tab?" });
const request = () => screen.findByRole("textbox", { name: /What do you want to build/ });

/** A sizing run the test ends itself. */
function pendingSizing() {
  let resolve!: (draft: PlanDraft) => void;
  let reject!: (error: unknown) => void;
  mocks.planSizeRequest.mockReturnValueOnce(
    new Promise<PlanDraft>((res, rej) => {
      resolve = res;
      reject = rej;
    }),
  );
  return { resolve: (d: PlanDraft) => act(async () => resolve(d)), reject: (e: unknown) => act(async () => reject(e)) };
}

describe("Plan tab", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.attachList.mockResolvedValue([]);
    mocks.projectFilesLike.mockResolvedValue([]);
    mocks.workNow.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] });
    usePlanning.setState({ texts: {}, runs: {}, views: {} });
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.projectGet.mockResolvedValue(billing);
    mocks.projectList.mockResolvedValue([aSummary(billing)]);
    mocks.activityList.mockResolvedValue([]);
    mocks.planGet.mockResolvedValue(null);
  });

  it("sizes a request and shows the size with its reasons", async () => {
    const run = pendingSizing();
    show();
    const box = await request();
    const size = screen.getByRole("button", { name: "Size this request" });
    expect(size).toBeDisabled();
    await userEvent.type(box, "Bill in many currencies");
    await userEvent.click(size);
    expect(mocks.planSizeRequest).toHaveBeenCalledWith("p1", "Bill in many currencies");
    expect(screen.getByRole("status")).toHaveTextContent("Reading the project to size this");
    expect(box).toHaveAttribute("readonly");
    expect(box).toHaveFocus();

    await run.resolve(draft);
    expect(await screen.findByRole("heading", { name: "Lodestone sizes this as large" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Sized as large");
    const why = screen.getByRole("region", { name: "Why large" });
    expect(within(why).getAllByRole("listitem").map((r) => r.textContent)).toEqual(draft.answer.reasons);
    expect(screen.getByRole("radio", { name: /Large/ })).toBeChecked();
    expect(screen.getByText("about 3.1M tokens")).toBeInTheDocument();
    expect(box).toHaveValue("Bill in many currencies");
    expect(screen.queryByRole("button", { name: /Size/ })).not.toBeInTheDocument();
  });

  it("changes the size, and puts it back when that cannot be saved", async () => {
    mocks.planGet.mockResolvedValue(draft);
    mocks.planSetSize.mockResolvedValueOnce({ ...draft, size: "small" });
    show();
    await userEvent.click(await screen.findByRole("radio", { name: /Small/ }));
    expect(mocks.planSetSize).toHaveBeenCalledWith("p1", "small");
    await waitFor(() => expect(screen.getByRole("radio", { name: /Small/ })).toBeChecked());
    // Lodestone's own answer stays.
    expect(screen.getByRole("heading", { name: "Lodestone sizes this as large" })).toBeInTheDocument();

    mocks.planGet.mockResolvedValue({ ...draft, size: "small" }); // what was saved
    mocks.planSetSize.mockRejectedValueOnce({ code: "storage", message: "Disk full.", details: null });
    await userEvent.click(screen.getByRole("radio", { name: /Medium/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Disk full.");
    expect(screen.getByRole("radio", { name: /Small/ })).toBeChecked();
  });

  it("runs a small request at once, or shows its task first", async () => {
    const small: PlanDraft = { ...draft, size: "small" };
    mocks.projectGet.mockResolvedValue({ ...billing, trusted_at: 1 });
    mocks.planGet.mockResolvedValue(small);
    mocks.planRunNow.mockResolvedValue({ ...small, roadmap_at: 30, approved_at: 40 });
    mocks.planApproved.mockResolvedValue([]);
    show();
    expect(await screen.findByRole("button", { name: "Draft the task first" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Run it now" }));
    expect(mocks.planRunNow).toHaveBeenCalledWith("p1");
    expect(await screen.findByText("Plan approved")).toBeInTheDocument();
  });

  it("goes on with the new size at once, but only when it is saved", async () => {
    let save!: (saved: PlanDraft) => void;
    mocks.planGet.mockResolvedValue({ ...draft, size: "medium" });
    mocks.planSetSize.mockReturnValueOnce(new Promise((resolve) => (save = resolve)));
    mocks.planAskQuestions.mockReturnValue(new Promise(() => {}));
    show();
    await userEvent.click(await screen.findByRole("radio", { name: /Large/ }));
    expect(screen.queryByRole("button", { name: "Draft the tasks" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Continue to questions" }));
    expect(mocks.planAskQuestions).not.toHaveBeenCalled();
    act(() => save(draft));
    await waitFor(() => expect(mocks.planAskQuestions).toHaveBeenCalledWith("p1"));
  });

  it("offers to size again only when the request changed", async () => {
    mocks.planGet.mockResolvedValue(draft);
    show();
    const box = await request();
    await userEvent.type(box, " ");
    expect(screen.queryByRole("button", { name: "Size again" })).not.toBeInTheDocument();
    await userEvent.type(box, "and PDFs");
    expect(screen.getByText("The request changed after it was sized.")).toBeInTheDocument();
    pendingSizing();
    await userEvent.click(screen.getByRole("button", { name: "Size again" }));
    expect(mocks.planSizeRequest).toHaveBeenCalledWith("p1", "Bill in many currencies and PDFs");
    expect(screen.queryByRole("radio", { name: /Large/ })).not.toBeInTheDocument();
  });

  it("says when Claude Code is asked again", async () => {
    pendingSizing();
    show();
    await userEvent.type(await request(), "Dark theme");
    await userEvent.click(screen.getByRole("button", { name: "Size this request" }));
    const announce = (project_id: string, attempt: number) =>
      act(() => tries.listeners.forEach((l) => l({ payload: { project_id, attempt, activity: { kind: "thinking" } } })));
    announce("p2", 2);
    expect(screen.getByRole("status")).toHaveTextContent("Reading the project");
    announce("p1", 2);
    expect(screen.getByRole("status")).toHaveTextContent("The first answer could not be used. Asking once more");
  });

  it("shows how long a run has been going and what it does, also when the connection is lost", async () => {
    pendingSizing();
    show();
    await userEvent.type(await request(), "Dark theme");
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      await userEvent.click(screen.getByRole("button", { name: "Size this request" }));
      const doing = (activity: Activity) =>
        act(() => tries.listeners.forEach((l) => l({ payload: { project_id: "p1", attempt: 1, activity } })));
      doing({ kind: "reading", file: "invoice.py" });
      act(() => vi.advanceTimersByTime(80_500));
      expect(screen.getByText("1 min 20 s, reading invoice.py")).toBeInTheDocument();

      doing({ kind: "retrying", attempt: 2, max: 10, status: null });
      expect(screen.getByRole("status")).toHaveTextContent(/^The connection was lost. Trying again$/);
      expect(screen.getByText("1 min 20 s, try 2 of 10")).toBeInTheDocument();
      doing({ kind: "retrying", attempt: 3, max: 10, status: 529 });
      expect(screen.getByRole("status")).toHaveTextContent("Anthropic could not answer (error 529)");
      doing({ kind: "thinking" });
      expect(screen.getByRole("status")).toHaveTextContent("Reading the project to size this");

      // Another tab does not start the clock again.
      await userEvent.click(screen.getByRole("tab", { name: "Board" }));
      await userEvent.click(screen.getByRole("tab", { name: "Plan" }));
      expect(await screen.findByText(/^1 min 2\d s, thinking$/)).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("cancels without calling it an error", async () => {
    const run = pendingSizing();
    mocks.planCancel.mockResolvedValue(null);
    show();
    const box = await request();
    await userEvent.type(box, "Dark theme");
    await userEvent.click(screen.getByRole("button", { name: "Size this request" }));
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(mocks.planCancel).toHaveBeenCalledWith("p1");
    expect(screen.getByRole("button", { name: "Stopping" })).toBeDisabled();
    await run.reject({ code: "cancelled", message: "Cancelled.", details: null });
    expect(await screen.findByRole("button", { name: "Size this request" })).toBeEnabled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(box).toHaveValue("Dark theme");
    expect(box).toHaveFocus();
  });

  it("explains a failure and can try again", async () => {
    mocks.planSizeRequest.mockRejectedValueOnce({ code: "run_failed", message: "Not signed in", details: "log" });
    show();
    await userEvent.type(await request(), "Dark theme");
    await userEvent.click(screen.getByRole("button", { name: "Size this request" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Not signed in");
    mocks.planSizeRequest.mockResolvedValueOnce(draft);
    await userEvent.click(screen.getByRole("button", { name: "Size this request" }));
    expect(await screen.findByRole("heading", { name: /sizes this as large/ })).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("keeps sizing, and unsent text, while another tab is open", async () => {
    pendingSizing();
    show();
    await userEvent.type(await request(), "Dark theme");
    await userEvent.click(screen.getByRole("tab", { name: "Board" }));
    await userEvent.click(screen.getByRole("tab", { name: "Plan" }));
    expect(await request()).toHaveValue("Dark theme");
    await userEvent.click(screen.getByRole("button", { name: "Size this request" }));
    await userEvent.click(screen.getByRole("tab", { name: "Board" }));
    await userEvent.click(screen.getByRole("tab", { name: "Plan" }));
    expect(await screen.findByRole("button", { name: "Cancel" })).toBeInTheDocument();
    expect(await request()).toHaveValue("Dark theme");
  });

  it("cannot size without Claude Code, but still shows the plan", async () => {
    mocks.healthCheck.mockResolvedValue(missing);
    mocks.planGet.mockResolvedValue(draft);
    show();
    await userEvent.type(await request(), " too");
    await waitFor(() => expect(screen.getByRole("button", { name: "Size again" })).toBeDisabled());
    expect(screen.getByRole("radio", { name: /Large/ })).toBeChecked();
  });

  it("says when the plan cannot be read", async () => {
    mocks.planGet.mockRejectedValue({ code: "storage", message: "Database locked.", details: null });
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("Database locked.");
  });

  it("starts from the Overview", async () => {
    const run = pendingSizing();
    show("overview");
    const go = await screen.findByRole("button", { name: "Continue" });
    expect(go).toBeDisabled();
    await userEvent.type(await request(), "Dark theme");
    await userEvent.click(go);
    expect(screen.getByRole("tab", { name: "Plan" })).toHaveAttribute("aria-selected", "true");
    expect(mocks.planSizeRequest).toHaveBeenCalledWith("p1", "Dark theme");
    expect(await screen.findByRole("button", { name: "Cancel" })).toBeInTheDocument();
    expect(await request()).toHaveFocus();

    // One request at a time.
    await userEvent.click(screen.getByRole("tab", { name: "Overview" }));
    expect(await screen.findByRole("button", { name: "Continue" })).toBeDisabled();
    await run.resolve(draft);
    await waitFor(async () => expect(await request()).toHaveValue(""));
  });

  it("asks the questions, keeps the answers, and goes back and forth", async () => {
    mocks.planGet.mockResolvedValue(draft);
    let answer!: (d: PlanDraft) => void;
    mocks.planAskQuestions.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Continue to questions" }));
    expect(mocks.planAskQuestions).toHaveBeenCalledWith("p1");
    expect(screen.getByRole("status")).toHaveTextContent("Reading the project to find what is unclear");
    expect(screen.getByRole("radio", { name: /Large/ })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeEnabled();

    await act(async () => answer(asked()));
    expect(await screen.findByRole("heading", { name: "Two questions before planning" })).toHaveFocus();
    expect(screen.getByRole("status")).toHaveTextContent("0 of 2 answered");
    const second = screen.getByRole("group", { name: "2. Convert old invoices?" });
    expect(within(second).getByRole("radio", { name: "No (default)" })).not.toBeChecked();
    mocks.planAnswer.mockResolvedValueOnce(asked(null, "Yes"));
    await userEvent.click(within(second).getByRole("radio", { name: "Yes" }));
    expect(mocks.planAnswer).toHaveBeenCalledWith("p1", 1, "Yes");
    expect(screen.getByRole("status")).toHaveTextContent("1 of 2 answered");

    // Back, and forward again without another run.
    await userEvent.click(screen.getByRole("button", { name: "Back" }));
    await userEvent.click(screen.getByRole("button", { name: "Continue to questions" }));
    expect(screen.getByRole("radio", { name: "Yes" })).toBeChecked();
    expect(mocks.planAskQuestions).toHaveBeenCalledTimes(1);
  });

  it("keeps an own answer that is half written, also when the screen goes away", async () => {
    mocks.planGet.mockResolvedValue(asked());
    const first = show();
    const own = await screen.findByRole("textbox", { name: "My own answer to question 1" });
    fireEvent.change(own, { target: { value: "On the day of" } });
    first.unmount();
    show();
    const again = await screen.findByRole("textbox", { name: "My own answer to question 1" });
    expect(again).toHaveValue("On the day of");
    mocks.planAnswerOwn.mockResolvedValueOnce(asked("On the day of", null));
    await userEvent.type(again, "{Control>}{Enter}{/Control}");
    expect(mocks.planAnswerOwn).toHaveBeenCalledWith("p1", 0, "On the day of");
  });

  it("shows two quick answers at once, and takes back one that is not saved", async () => {
    mocks.planGet.mockResolvedValue(asked());
    let first!: (d: PlanDraft) => void;
    mocks.planAnswer.mockReturnValueOnce(new Promise((resolve) => (first = resolve)));
    mocks.planAnswer.mockRejectedValueOnce({ code: "storage", message: "Disk full.", details: null });
    show();
    await userEvent.click(await screen.findByRole("radio", { name: "On payment" }));
    await userEvent.click(screen.getByRole("radio", { name: "Yes" }));
    mocks.planGet.mockResolvedValue(asked("On payment", null));
    await act(async () => first(asked("On payment", null)));
    expect(await screen.findByRole("alert")).toHaveTextContent("The answer to question 2 was not saved. Disk full.");
    await waitFor(() => expect(screen.getByRole("radio", { name: "Yes" })).not.toBeChecked());
    expect(screen.getByRole("radio", { name: "On payment" })).toBeChecked();
  });

  it("skips the questions when nothing is unclear", async () => {
    mocks.planGet.mockResolvedValue(draft);
    mocks.planAskQuestions.mockResolvedValueOnce({ ...draft, questions: [] });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Continue to questions" }));
    expect(await screen.findByText(/Nothing is unclear/)).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: /before planning/ })).not.toBeInTheDocument();
  });

  it("explains why there are no questions, and asks only for a large request", async () => {
    mocks.planGet.mockResolvedValue(draft);
    mocks.planAskQuestions.mockRejectedValueOnce({ code: "run_failed", message: "Not signed in", details: null });
    mocks.planSetSize.mockResolvedValueOnce({ ...draft, size: "medium" });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Continue to questions" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Could not find the questions");
    expect(alert).toHaveTextContent("Not signed in");
    await userEvent.click(screen.getByRole("radio", { name: /Medium/ }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Continue to questions" })).not.toBeInTheDocument());
  });
});
