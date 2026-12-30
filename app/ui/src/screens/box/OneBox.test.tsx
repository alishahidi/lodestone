import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { Related } from "@/bindings";
import { useBox } from "@/stores/box";
import { usePlanning } from "@/stores/planning";
import { useUnderstood } from "@/stores/understood";
import { aBudget, aProject, aTask, healthy } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { OneBox } from "./OneBox";

const { commands, quiet } = vi.hoisted(() => {
  const names = ["requestDetect", "requestUnderstand", "requestDo", "walkTalk", "walkStart", "taskBoard", "taskPause", "workNow", "budgetWorkspace", "projectList", "libraryItems", "branchSuggest", "gitNow", "healthCheck", "planGet"] as const;
  return { commands: Object.fromEntries(names.map((n) => [n, vi.fn()])) as Record<(typeof names)[number], ReturnType<typeof vi.fn>>, quiet: { listen: () => Promise.resolve(() => undefined) } };
});
vi.mock("@/bindings", () => ({ commands, events: {}, tauriEvents: { dragEnter: quiet, dragLeave: quiet, dragDrop: quiet } }));

const api = { ...aProject("p1", "w1", "billing-api"), trusted_at: 1 };
const web = { ...aProject("p2", "w1", "web-app"), trusted_at: 1 };
const nothing: Related = { project: null, others: [], branches: [], uses: [], document: null };
const show = () => renderWithProviders(<OneBox projects={[api]} open={api} workspaceId="w1" textKey="p1" />);
const box = () => screen.getByRole("textbox", { name: /What do you want/ });

beforeEach(() => {
  vi.resetAllMocks();
  useBox.setState({ mode: "ask", picked: {}, about: {} });
  useUnderstood.setState({ known: {} });
  usePlanning.setState({ texts: {} });
  commands.healthCheck.mockResolvedValue(healthy);
  commands.projectList.mockResolvedValue([]);
  commands.libraryItems.mockResolvedValue([]);
  commands.planGet.mockResolvedValue(null);
  commands.requestDetect.mockResolvedValue(nothing);
  commands.budgetWorkspace.mockResolvedValue(aBudget());
  commands.workNow.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
});

it("shows what belongs to the words with its reason, and remembers what was taken away", async () => {
  commands.requestDetect.mockResolvedValue({ ...nothing, others: [{ id: "p3", name: "billing-config", is_on: true, is_linked: true, why: "It has the settings." }], document: "create a document" });
  show();
  await userEvent.type(box(), "Merge staging and create a document");
  const chip = await screen.findByRole("button", { name: "Read billing-config too" });
  expect(chip).toHaveAttribute("aria-pressed", "true");
  expect(chip.title).toContain("It has the settings.");
  expect(screen.getByRole("list", { name: "Found for this" })).toHaveTextContent("Document");
  await userEvent.click(chip);
  expect(chip).toHaveAttribute("aria-pressed", "false");
  expect(useBox.getState().picked.p1).toEqual({ "billing-config": false });
});

it("answers what runs by itself, and gives the words to Claude Code when they mean something else", async () => {
  show();
  await userEvent.type(box(), "what is running?");
  // The words are a guess, so the usual way stays the main one.
  expect(screen.getByRole("button", { name: "Continue" })).toBeEnabled();
  await userEvent.click(screen.getByRole("button", { name: "See what runs now" }));
  expect(await screen.findByText("Nothing runs, and nothing waits for you.")).toBeVisible();
  expect(commands.requestUnderstand).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("button", { name: "I mean something else" }));
  expect(screen.getByRole("button", { name: "Continue" })).toBeEnabled();
});

it("pauses the task that is named, after a click", async () => {
  commands.taskBoard.mockResolvedValue({ milestones: [], tasks: [aTask(1, { status: "in_progress" })], over_estimate: [] });
  show();
  await userEvent.type(box(), "stop BIL-1");
  await userEvent.click(screen.getByRole("button", { name: "Pause BIL-1" }));
  const pause = await within(await screen.findByRole("region", { name: "This pauses a task" })).findByRole("button", { name: "Pause BIL-1" });
  expect(commands.taskPause).not.toHaveBeenCalled();
  await userEvent.click(pause);
  await waitFor(() => expect(commands.taskPause).toHaveBeenCalledTimes(1));
});

it("only talks when the user wants only that", async () => {
  useBox.setState({ mode: "talk" });
  commands.walkTalk.mockResolvedValue({ walk: { id: "w9", project_id: "p1", steps: [], talk: [] }, verdict: null, why: [] });
  show();
  await userEvent.type(box(), "Is a queue better here?");
  await userEvent.click(screen.getByRole("button", { name: "Talk" }));
  await waitFor(() => expect(commands.walkTalk).toHaveBeenCalledWith("p1", "Is a queue better here?", {}));
});

it("offers commands after a slash", async () => {
  show();
  await userEvent.type(box(), "/pl");
  await userEvent.click(await screen.findByRole("button", { name: /^\/plan/ }));
  expect(box()).toHaveValue("/plan ");
});

it("takes the project that the words are about when none is open, until the user chooses", async () => {
  const web2 = { id: "p2", name: "web-app", is_on: true, is_linked: false, why: "You name it." };
  // Without a project it answers with the one that is named, or with the last one that was worked on.
  commands.requestDetect.mockImplementation(async (_: string, project: string | null, words: string) => {
    if (project) return { ...nothing, project: { ...web2, id: project }, others: words.includes("web-app") ? [web2] : [] };
    return { ...nothing, project: web2 };
  });
  renderWithProviders(<OneBox projects={[api, web]} open={null} workspaceId="w1" textKey="home-w1" />);
  const project = screen.getByRole("combobox", { name: "Project" });
  expect(project).toHaveTextContent("billing-api");
  // The project that the user looks at stays, whatever was worked on last.
  await userEvent.type(box(), "Fix the header");
  await waitFor(() => expect(commands.requestDetect).toHaveBeenLastCalledWith("w1", "p1", "Fix the header"));
  expect(project).toHaveTextContent("billing-api");
  await userEvent.type(box(), " of web-app");
  await waitFor(() => expect(project).toHaveTextContent("web-app"));
  expect(usePlanning.getState().texts["home-w1"]).toBe("Fix the header of web-app");
});

it("begins nothing when the words are changed while they are read", async () => {
  useBox.setState({ mode: "go" });
  let say: (answer: unknown) => void = () => undefined;
  commands.requestUnderstand.mockImplementation(() => new Promise((resolve) => (say = resolve)));
  commands.walkStart.mockReturnValue(new Promise(() => undefined));
  show();
  await userEvent.type(box(), "Fix the total");
  await userEvent.click(screen.getByRole("button", { name: "Do it" }));
  await waitFor(() => expect(commands.requestUnderstand).toHaveBeenCalledTimes(1));
  await userEvent.type(box(), ", but not the tests");
  say({ kind: "bug", steps: [{ step: "change", words: "Fix the total", quote: "Fix the total", branch: null }], place: "current", branch: null, gives: "", question: null });
  await waitFor(() => expect(screen.getByRole("button", { name: "Do it" })).not.toHaveAttribute("aria-busy", "true"));
  expect(box()).toHaveValue("Fix the total, but not the tests");
  expect(commands.walkStart).not.toHaveBeenCalled();
});

it("does not send words by itself when they can mean something without Claude Code", async () => {
  useBox.setState({ mode: "go" });
  commands.requestUnderstand.mockResolvedValue(null);
  const send = async (words: string) => {
    usePlanning.setState({ texts: { p1: words } });
    const { unmount } = renderWithProviders(<OneBox projects={[api]} open={api} workspaceId="w1" textKey="p1" sendNow={words} />);
    await screen.findByRole("button", { name: /Do it|Continue/ });
    await new Promise((done) => setTimeout(done, 700));
    unmount();
  };
  await send("Why is the total wrong in the list?");
  const sent = commands.requestUnderstand.mock.calls.length + commands.requestDo.mock.calls.length;
  expect(sent).toBeGreaterThan(0);
  await send("stop BIL-1");
  expect(commands.requestUnderstand.mock.calls.length + commands.requestDo.mock.calls.length).toBe(sent);
});
