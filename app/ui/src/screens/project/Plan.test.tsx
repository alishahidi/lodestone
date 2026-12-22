import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlanDraft } from "@/bindings";
import { usePlanning } from "@/stores/planning";
import { aProject, aSummary, healthy, missing } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { ProjectScreen } from "./ProjectScreen";

const mocks = vi.hoisted(() => ({
  healthCheck: vi.fn(),
  projectGet: vi.fn(),
  projectList: vi.fn(),
  activityList: vi.fn(),
  planGet: vi.fn(),
  planSizeRequest: vi.fn(),
  planSetSize: vi.fn(),
  planCancel: vi.fn(),
}));
type TryListener = (e: { payload: { project_id: string; attempt: number } }) => void;
const tries = vi.hoisted(() => ({ listeners: [] as TryListener[] }));
vi.mock("@/bindings", () => ({
  commands: mocks,
  events: { planTry: { listen: (l: TryListener) => Promise.resolve(tries.listeners.push(l)) } },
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
    usePlanning.setState({ texts: {}, attempts: {} });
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

    mocks.planSetSize.mockRejectedValueOnce({ code: "storage", message: "Disk full.", details: null });
    await userEvent.click(screen.getByRole("radio", { name: /Medium/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Disk full.");
    expect(screen.getByRole("radio", { name: /Small/ })).toBeChecked();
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
      act(() => tries.listeners.forEach((l) => l({ payload: { project_id, attempt } })));
    announce("p2", 2);
    expect(screen.getByRole("status")).toHaveTextContent("Reading the project");
    announce("p1", 2);
    expect(screen.getByRole("status")).toHaveTextContent("The first answer could not be used. Asking once more");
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
});
