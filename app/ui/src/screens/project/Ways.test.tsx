import { useState, type ReactNode } from "react";
import { MemoryRouter } from "react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, renderHook, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { BranchChoice, NewWalk, Understood } from "@/bindings";
import { useBox } from "@/stores/box";
import { useBranches } from "@/stores/branches";
import { usePlanning } from "@/stores/planning";
import { useUnderstood } from "@/stores/understood";
import { aProject, aSummary, healthy } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { useStartWalk } from "@/queries/walks";
import type { OtherMerge } from "./OtherMerges";
import { Ways } from "./Ways";

const { commands } = vi.hoisted(() => ({ commands: { requestUnderstand: vi.fn(), walkStart: vi.fn(), walkEnds: vi.fn(), projectList: vi.fn(), branchSuggest: vi.fn(), gitNow: vi.fn(), healthCheck: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const text = "Look at the login";
const asks: Understood = { kind: "fix", steps: [], place: "current", branch: null, gives: "The login works.", question: "What is wrong with it?" };
const tells: Understood = { kind: "report", steps: [{ step: "answer", words: "Say how the login works", quote: "Look at", branch: null }], place: "current", branch: null, gives: "An answer.", question: null };

/** What the backend says when a request begins. */
const started = { walk: { id: "w1", project_id: "p1", request: text, state: "running", steps: [], talk: [] }, verdict: null, why: [] };

beforeEach(() => {
  vi.resetAllMocks();
  useUnderstood.setState({ known: {}, edited: {} });
  useBox.setState({ mode: "ask", picked: {}, about: {} });
  useBranches.setState({ chosen: {}, named: {} });
  commands.healthCheck.mockResolvedValue(healthy);
  commands.projectList.mockResolvedValue([]);
  commands.branchSuggest.mockResolvedValue({ choice: { name: "main", base: "main", finish: "merge", is_new: false }, new: { name: "feat/login", base: "main", finish: "merge", is_new: true }, options: [] });
});

it("says what it understood, asks one question, and starts nothing before the click", async () => {
  commands.requestUnderstand.mockResolvedValueOnce(asks).mockResolvedValueOnce(tells);
  commands.walkStart.mockResolvedValue(started);
  renderWithProviders(<Ways project={{ ...aProject("p1", "w1", "billing-api"), trusted_at: 1 }} onText={vi.fn()} text={text} planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  expect(commands.requestUnderstand).toHaveBeenCalledWith("p1", text, "", null, "");
  await userEvent.type(await screen.findByLabelText("Your answer"), "Only tell me how it works");
  await userEvent.click(screen.getByRole("button", { name: "Answer" }));
  expect(commands.requestUnderstand).toHaveBeenLastCalledWith("p1", text, "Only tell me how it works", asks, "");
  expect(await screen.findByRole("heading", { name: "Only a report" })).toBeVisible();
  expect(commands.walkStart).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("button", { name: "Get the answer" }));
  await waitFor(() => expect(commands.walkStart).toHaveBeenCalledTimes(1));
  expect(commands.walkStart.mock.calls[0]?.[0]).toMatchObject({ way: "answer", understood: { steps: [{ step: "answer" }] } });
});

it("shows a question from right to left, once, and numbers only several steps", async () => {
  const words = "بگو که نام چه مراحلی را طی می‌کند.";
  const step = { step: "answer" as const, words, quote: "نام", branch: null };
  commands.requestUnderstand.mockResolvedValueOnce({ ...tells, kind: "investigate", steps: [step], gives: "پاسخ" });
  const project = { ...aProject("p1", "w1", "billing-api"), trusted_at: 1 };
  const { unmount } = renderWithProviders(<Ways project={project} onText={vi.fn()} text={text} planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  expect(await screen.findByRole("heading", { name: "Only an answer" })).toBeVisible();
  const item = screen.getByText(words).closest("li");
  expect(item).toHaveAttribute("dir", "auto");
  expect(item?.textContent).toBe(words);
  expect(screen.queryByText("پاسخ")).toBeNull();
  unmount();

  useUnderstood.setState({ known: {} });
  commands.requestUnderstand.mockResolvedValueOnce({ ...tells, steps: [step, { ...step, step: "change", words: "Correct it there" }], gives: "A better name" });
  renderWithProviders(<Ways project={project} onText={vi.fn()} text={text} planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  expect((await screen.findByText("Correct it there")).closest("li")).toHaveTextContent(/^2\.\s*Correct it there$/);
  expect(screen.getByText("A better name")).toBeVisible();
});

it("says before the start that a change after an answer waits for a click", async () => {
  const step = (name: "answer" | "change") => ({ step: name, words: name, quote: "Look at it", branch: null });
  commands.requestUnderstand.mockResolvedValue({ kind: "fix", steps: [step("answer"), step("change")], place: "current", branch: null, gives: "", question: null });
  renderWithProviders(<Ways project={{ ...aProject("p1", "w1", "billing-api"), trusted_at: 1 }} onText={vi.fn()} text="Look at it" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  expect(await screen.findByText(/A change after an answer waits for your click\./)).toBeVisible();
});

it("says which other project, skill and document belong to a request, and why", async () => {
  const all: Understood = { ...tells, projects: [{ name: "billing-config", changes: false, why: "It has the settings of this service." }], uses: ["reviewer"], document: { title: "Currency rate", quote: "Look at" } };
  commands.requestUnderstand.mockResolvedValue(all);
  renderWithProviders(<Ways project={{ ...aProject("p1", "w1", "billing-api"), trusted_at: 1 }} onText={vi.fn()} text="Look at it" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  const list = await screen.findByRole("list", { name: "Also used" });
  expect(list).toHaveTextContent("Named, but not read: billing-config. It has the settings of this service.");
  expect(list).toHaveTextContent("From the library: reviewer");
  expect(list).toHaveTextContent("Document: Currency rate");
});

it("gives the work everything that the user said, not only the first words", async () => {
  const unclear: Understood = { ...asks, question: "What should be better?" };
  const first: Understood = { kind: "fix", steps: [{ step: "change", words: "Refuse an empty name", quote: "empty name", branch: null }, { step: "push", words: "Push it", quote: "push", branch: null }], place: "current", branch: null, gives: "It is refused.", question: null };
  const second: Understood = { ...first, steps: [{ ...first.steps[0]!, words: "Refuse an empty name with a new error" }] };
  commands.requestUnderstand.mockResolvedValueOnce(unclear).mockResolvedValueOnce(first).mockResolvedValueOnce(second);
  commands.walkStart.mockResolvedValue(started);
  usePlanning.setState({ texts: { p1: "make it better" } });
  const onPlan = vi.fn();
  renderWithProviders(<Ways project={{ ...aProject("p1", "w1", "billing-api"), trusted_at: 1 }} onText={vi.fn()} text="make it better" planLabel="Plan it" disabled={false} onPlan={onPlan} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  await userEvent.type(await screen.findByLabelText("Your answer"), "An empty name must not be saved");
  await userEvent.click(screen.getByRole("button", { name: "Answer" }));
  await userEvent.type(await screen.findByLabelText("Is something different? Say it here."), "Make a new error for it");
  await userEvent.click(screen.getByRole("button", { name: "Correct it" }));
  await screen.findByText("Refuse an empty name with a new error");
  expect(commands.requestUnderstand).toHaveBeenLastCalledWith("p1", "make it better", "An empty name must not be saved\nMake a new error for it", first, "");

  await userEvent.click(screen.getByRole("button", { name: "Do it now" }));
  await waitFor(() => expect(commands.walkStart).toHaveBeenCalledTimes(1));
  expect((commands.walkStart.mock.calls[0]![0] as NewWalk).request).toBe(
    "Refuse an empty name with a new error\n\nThe request, in the user's words:\nmake it better\n\nThe user was asked: What should be better?\nThe user answered: An empty name must not be saved\n\nThe user then said: Make a new error for it",
  );
  await waitFor(() => expect(usePlanning.getState().texts.p1).toBeUndefined());
});

it("gives a plan everything that the user said", async () => {
  const known: Understood = { ...tells, steps: [{ ...tells.steps[0]!, step: "change", words: "Refuse an empty name" }] };
  useUnderstood.setState({ known: { p1: { request: "make it better", answer: known, said: [{ question: null, words: "Only the name" }] } } });
  const onPlan = vi.fn();
  renderWithProviders(<Ways project={{ ...aProject("p1", "w1", "billing-api"), trusted_at: 1 }} onText={vi.fn()} text="make it better" planLabel="Plan it" disabled={false} onPlan={onPlan} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Other ways" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: /Plan it/ }));
  expect(onPlan).toHaveBeenCalledWith(expect.stringMatching(/^Refuse an empty name\n[^]*make it better[^]*Only the name$/), expect.any(Function));
});

it("begins at once with \"Just do it\", but still shows a question", async () => {
  const change: Understood = { ...tells, kind: "fix", steps: [{ step: "change", words: "Refuse an empty name", quote: "Fix", branch: null }] };
  commands.requestUnderstand.mockResolvedValueOnce(asks).mockResolvedValueOnce(change);
  commands.walkStart.mockResolvedValue(started);
  const project = { ...aProject("p1", "w1", "billing-api"), trusted_at: 1 };
  const ways = <Ways project={project} onText={vi.fn()} text="Fix the name" mode="go" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />;
  const { unmount } = renderWithProviders(ways);
  await userEvent.click(await screen.findByRole("button", { name: "Do it" }));
  expect(await screen.findByLabelText("Your answer")).toBeVisible();
  expect(commands.walkStart).not.toHaveBeenCalled();
  unmount();

  useUnderstood.setState({ known: {} });
  renderWithProviders(ways);
  await userEvent.click(await screen.findByRole("button", { name: "Do it" }));
  await waitFor(() => expect(commands.walkStart).toHaveBeenCalledTimes(1));
});

it("gives the work the prompt as the user changed it, and leaves out a project that they do not want", async () => {
  const all: Understood = {
    ...tells,
    steps: [{ step: "change", words: "Refuse it", quote: "Refuse", branch: null }],
    projects: [{ name: "billing-config", changes: false, why: "It has the settings." }],
    brief: { done_when: ["An empty name is refused."], not_in_it: [], assumed: ["Only on the server."] },
  };
  commands.requestUnderstand.mockResolvedValue(all);
  commands.walkStart.mockResolvedValue(started);
  renderWithProviders(<Ways project={{ ...aProject("p1", "w1", "billing-api"), trusted_at: 1 }} onText={vi.fn()} text="Refuse it" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  expect(await screen.findByRole("list", { name: "Done when" })).toHaveTextContent("An empty name is refused.");
  expect(screen.getByRole("list", { name: "Assumed" })).toHaveTextContent("Only on the server.");
  await userEvent.click(screen.getByRole("button", { name: "Leave out billing-config" }));
  expect(screen.queryByRole("list", { name: "Also used" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Show the whole prompt" }));
  const prompt = screen.getByRole("textbox", { name: "The whole prompt" });
  expect(prompt).toHaveValue("Refuse it\n\nDone when:\n- An empty name is refused.\n\nAssumed, because the request does not say it:\n- Only on the server.");
  await userEvent.type(prompt, " Say it in the log.");
  await userEvent.click(screen.getByRole("button", { name: "Do it now" }));
  await waitFor(() => expect((commands.walkStart.mock.calls[0]?.[0] as NewWalk | undefined)?.request).toMatch(/Only on the server\. Say it in the log\.$/));
});

it("begins nothing elsewhere when the own merge is refused, and keeps the words of one that did not begin", async () => {
  const api = { ...aProject("p1", "w1", "billing-api"), trusted_at: 1 };
  const config = { ...aProject("p2", "w1", "billing-config"), trusted_at: 1 };
  const others = [{ project: config, from: "staging", into: "develop", why: "" }] as unknown as OtherMerge[];
  const understood = { kind: "pull", steps: [], place: "current", branch: null, gives: "", question: null } as unknown as Understood;
  const client = new QueryClient();
  const { result } = renderHook(() => useStartWalk(api.id), { wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider> });
  const go = () => result.current.mutateAsync({ request: "merge", typed: "", understood, way: "normal", ends: null, others });
  commands.walkStart.mockRejectedValueOnce({ code: "invalid", message: "Another branch is checked out now.", details: null });
  await expect(go()).rejects.toMatchObject({ code: "invalid" });
  expect(commands.walkStart).toHaveBeenCalledTimes(1);
  commands.walkStart.mockResolvedValueOnce({ walk: { id: "w1", project_id: "p1", request: "merge", state: "running", steps: [], talk: [] }, verdict: null, why: [] });
  commands.walkStart.mockRejectedValueOnce({ code: "invalid", message: "No such branch.", details: null });
  await go();
  expect(usePlanning.getState().texts["p2"]).toBe("Merge staging into develop");
  // What stands there already stays, and nothing of the new words is lost.
  usePlanning.setState({ texts: { p2: "Something else" } });
  commands.walkStart.mockResolvedValueOnce({ walk: { id: "w1", project_id: "p1", request: "merge", state: "running", steps: [], talk: [] }, verdict: null, why: [] });
  commands.walkStart.mockRejectedValueOnce({ code: "invalid", message: "No such branch.", details: null });
  await go();
  expect(usePlanning.getState().texts["p2"]).toBe("Something else\n\nMerge staging into develop");
});

it("merges into the chosen branch, and into one of another project that the user chooses", async () => {
  const api = { ...aProject("p1", "w1", "billing-api"), trusted_at: 1 };
  const config = { ...aProject("p2", "w1", "billing-config"), trusted_at: 1 };
  const feature = { name: "feat/push", base: "feat/push", finish: "merge" as const, is_new: false };
  const option = (name: string) => ({ name, tasks: 0, why_not: null });
  const idea = (names: string[]) => ({ choice: { ...feature, name: "staging", base: "staging" }, new: { ...feature, is_new: true }, options: names.map(option) });
  commands.projectList.mockResolvedValue([aSummary(api), aSummary(config)]);
  commands.branchSuggest.mockImplementation((id: string) => Promise.resolve(id === "p1" ? idea(["staging", "feat/push"]) : idea(["staging", "feature/push-settings"])));
  const words = "merge staging into this branch, also in the config project";
  const heard: Understood = { kind: "pull", steps: [{ step: "get", words: "Bring staging in", quote: "merge staging", branch: "staging" }, { step: "test", words: "Test it", quote: "merge", branch: null }], place: "current", branch: null, gives: "Merged.", question: null, projects: [{ name: "billing-config", changes: true, why: "It gets the merge too." }] };
  commands.requestUnderstand.mockResolvedValue(heard);
  commands.walkStart.mockResolvedValue({ walk: { id: "w1", project_id: "p1", request: words, state: "running", steps: [], talk: [] }, verdict: null, why: [] });
  commands.walkEnds.mockResolvedValue({ from: "staging", into: "feat/push", is_new: false });
  useBranches.setState({ chosen: { p1: feature }, named: {} });
  renderWithProviders(<Ways project={api} onText={vi.fn()} text={words} planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  // Claude Code is told which branch "this branch" is.
  expect(commands.requestUnderstand.mock.calls[0]?.[4]).toContain('"This branch", "my branch" and "here" mean feat/push');

  // No branch there has the same name, so nothing starts before the user chose one.
  const branch = await screen.findByRole("combobox", { name: "Branch of billing-config" });
  await userEvent.click(screen.getByRole("button", { name: "Start" }));
  expect(commands.walkStart).not.toHaveBeenCalled();
  await userEvent.click(branch);
  await userEvent.click(await screen.findByRole("option", { name: /feature\/push-settings/ }));
  await userEvent.click(screen.getByRole("button", { name: "Start" }));
  await waitFor(() => expect(commands.walkStart).toHaveBeenCalledTimes(2));
  const [own, other] = commands.walkStart.mock.calls.map(([walk]) => walk as NewWalk);
  expect(other).toMatchObject({ project_id: "p2", waits: true, ends: { from: "staging", into: "feature/push-settings" } });
  expect(other?.understood).toMatchObject({ place: "named", branch: "feature/push-settings", document: null, projects: [] });
  // No session reads the project with the settings.
  expect(other?.understood.steps.map((s) => s.step)).toEqual(["get"]);
  expect(own).toMatchObject({ project_id: "p1", waits: false, branch: feature, ends: { from: "staging", into: "feat/push" } });
});

const merges: Understood = { kind: "pull", steps: [{ step: "get", words: "Bring develop in", quote: "merge develop", branch: "develop" }, { step: "test", words: "Test it", quote: "test", branch: null }], place: "current", branch: null, gives: "Merged.", question: null };
const trusted = { ...aProject("p1", "w1", "billing-api"), trusted_at: 1 };

it("says itself which branch gets the merge, says it anew for another branch, and starts nothing when it cannot", async () => {
  commands.requestUnderstand.mockResolvedValue(merges);
  commands.walkEnds.mockImplementation((_: string, __: Understood, branch: BranchChoice | null) => branch?.is_new ? Promise.reject({ code: "invalid", message: "The new branch has nothing to merge yet.", details: null }) : Promise.resolve({ from: "develop", into: branch?.name ?? "feat/login", is_new: false }));
  renderWithProviders(<Ways project={trusted} onText={vi.fn()} text="merge develop and test it" mode="go" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  // Also who wants it at once sees this line first.
  await userEvent.click(await screen.findByRole("button", { name: "Do it" }));
  await waitFor(() => expect(screen.getByLabelText("The merge")).toHaveTextContent("develop→goes intofeat/login"));
  expect(commands.walkStart).not.toHaveBeenCalled();
  act(() => useBranches.getState().choose("p1", { name: "main", base: "main", finish: "merge", is_new: false }));
  await waitFor(() => expect(screen.getByLabelText("The merge")).toHaveTextContent("main"));
  act(() => useBranches.getState().choose("p1", { name: "test/x", base: "main", finish: "merge", is_new: true }));
  expect(await screen.findByRole("alert")).toHaveTextContent("nothing to merge yet");
  await userEvent.click(screen.getByRole("button", { name: "Start" }));
  expect(commands.walkStart).not.toHaveBeenCalled();
});

it("says before the start that files are not committed where the merge goes, and only there", async () => {
  commands.requestUnderstand.mockResolvedValue(merges);
  commands.gitNow.mockResolvedValue({ branch: "feat/login", changed: 2 });
  commands.walkEnds.mockImplementation((_: string, __: Understood, branch: BranchChoice | null) => Promise.resolve({ from: "develop", into: branch?.name ?? "feat/login", is_new: false }));
  renderWithProviders(<Ways project={trusted} onText={vi.fn()} text="merge develop and test it" mode="go" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Do it" }));
  expect(await screen.findByText(/2 files in feat\/login are not committed/)).toBeVisible();
  expect(screen.getByRole("link", { name: "Look at them and commit" })).toHaveAttribute("href", "/p/p1/code");
  act(() => useBranches.getState().choose("p1", { name: "main", base: "main", finish: "merge", is_new: false }));
  await waitFor(() => expect(screen.getByLabelText("The merge")).toHaveTextContent("main"));
  expect(screen.queryByText(/not committed/)).toBeNull();
});

it("reads a changed prompt again before anything starts", async () => {
  commands.requestUnderstand.mockResolvedValue(merges);
  commands.walkEnds.mockResolvedValue({ from: "develop", into: "feat/login", is_new: false });
  function Box() {
    const [words, setWords] = useState("merge develop and test it");
    return <Ways project={trusted} text={words} onText={setWords} planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />;
  }
  const { unmount } = renderWithProviders(<Box />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  await userEvent.click(await screen.findByRole("button", { name: "Show the whole prompt" }));
  const prompt = screen.getByRole("textbox", { name: "The whole prompt" });
  await userEvent.clear(prompt);
  await userEvent.type(prompt, "merge main");
  expect(screen.queryByRole("button", { name: "Start" })).toBeNull();
  // It is still there when the user comes back.
  unmount();
  renderWithProviders(<Box />);
  await userEvent.click(await screen.findByRole("button", { name: "Read it again" }));
  expect(commands.requestUnderstand).toHaveBeenLastCalledWith("p1", "merge main", "", null, "");
  expect(await screen.findByRole("button", { name: "Start" })).toBeVisible();
});

const change = (words: string, more: Partial<Understood> = {}): Understood => ({ kind: "feature", steps: [{ step: "change", words, quote: words, branch: null }], place: "current", branch: null, gives: "It is done.", question: null, ...more });

it.each(["Rewrite the whole project", "تمام پروژه رو از صفر بازنویسی کن"])("shows a large request first, with a plan as the main way: %s", async (words) => {
  commands.requestUnderstand.mockResolvedValue(change(words));
  commands.walkStart.mockResolvedValue(started);
  const onPlan = vi.fn();
  renderWithProviders(<Ways project={trusted} onText={vi.fn()} text={words} mode="go" planLabel="Plan it" disabled={false} onPlan={onPlan} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Do it" }));
  expect(await screen.findByText(/This is large\. Plan it first\?/)).toBeVisible();
  expect(onPlan).not.toHaveBeenCalled();
  expect(commands.walkStart).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "Plan it" })).toHaveAttribute("data-send");
  // At once stays possible beside it, and then the checks run.
  await userEvent.click(screen.getByRole("button", { name: "Do it now, with checks" }));
  await waitFor(() => expect(commands.walkStart.mock.calls[0]?.[0]).toMatchObject({ way: "quick_checked" }));
});

it("shows a large request with several steps first too, and plans it", async () => {
  const words = "Rewrite the whole project and test it";
  const heard = change("Rewrite it");
  commands.requestUnderstand.mockResolvedValue({ ...heard, steps: [...heard.steps, { step: "test", words: "Test it", quote: "test it", branch: null }] });
  const onPlan = vi.fn();
  renderWithProviders(<Ways project={trusted} onText={vi.fn()} text={words} mode="go" planLabel="Plan it" disabled={false} onPlan={onPlan} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Do it" }));
  expect(await screen.findByText(/This is large\. Plan it first\?/)).toBeVisible();
  expect(commands.walkStart).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "Start" })).not.toHaveAttribute("data-send");
  await userEvent.click(screen.getByRole("button", { name: "Plan it" }));
  expect(onPlan).toHaveBeenCalledWith(words, expect.any(Function));
});

it("does not call a document large, whatever it is about", async () => {
  commands.requestUnderstand.mockResolvedValue({ ...tells, steps: [], document: { title: "The architecture", quote: "document" } });
  renderWithProviders(<Ways project={trusted} onText={vi.fn()} text="Write a document about the architecture" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  expect(await screen.findByRole("button", { name: "Start" })).toHaveAttribute("data-send");
  expect(screen.queryByText(/This is large/)).toBeNull();
});

it("makes \"Answer\" the main button when something was asked, and the ways around it quiet", async () => {
  commands.requestUnderstand.mockResolvedValue(asks);
  renderWithProviders(<Ways project={trusted} onText={vi.fn()} text={text} mode="go" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Do it" }));
  const answer = await screen.findByRole("button", { name: "Answer" });
  // Ctrl+Enter in the box presses the only one that has this.
  expect(answer).toHaveAttribute("data-send");
  expect(answer).toHaveClass("bg-fill");
  expect(document.querySelectorAll("[data-send]")).toHaveLength(1);
  expect(screen.getByRole("button", { name: "Do it now" })).not.toHaveClass("bg-fill");
  // Without words it leads to the field, and begins nothing.
  await userEvent.click(answer);
  expect(screen.getByLabelText("Your answer")).toHaveFocus();
  expect(commands.requestUnderstand).toHaveBeenCalledTimes(1);
  expect(commands.walkStart).not.toHaveBeenCalled();
});

const around = new QueryClient({ defaultOptions: { queries: { retry: false } } });
const Around = ({ children }: { children: ReactNode }) => <QueryClientProvider client={around}><MemoryRouter>{children}</MemoryRouter></QueryClientProvider>;

it("waits with a press until it is known what belongs to the words, and then sends once", async () => {
  commands.requestUnderstand.mockResolvedValue(asks);
  const ways = (isKnown: boolean, words = text) => <Ways project={trusted} onText={vi.fn()} text={words} isKnown={isKnown} mode="go" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />;
  const { rerender } = render(ways(false), { wrapper: Around });
  const button = await screen.findByRole("button", { name: "Do it" });
  await userEvent.click(button);
  expect(commands.requestUnderstand).not.toHaveBeenCalled();
  expect(button).toHaveAttribute("aria-disabled", "true");
  rerender(ways(true));
  await waitFor(() => expect(commands.requestUnderstand).toHaveBeenCalledTimes(1));
});

it("forgets a press that waits when other words are written", async () => {
  const ways = (isKnown: boolean, words: string) => <Ways project={trusted} onText={vi.fn()} text={words} isKnown={isKnown} mode="go" planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />;
  const { rerender } = render(ways(false, text), { wrapper: Around });
  await userEvent.click(await screen.findByRole("button", { name: "Do it" }));
  rerender(ways(false, `${text} and`));
  rerender(ways(true, `${text} and`));
  await new Promise((done) => setTimeout(done, 50));
  expect(commands.requestUnderstand).not.toHaveBeenCalled();
});

it.each([["go", 1, 0], ["ask", 1, 0], ["answer", 0, 1]] as const)("sends once when words of the queue and an early press come together: %s", async (mode, reads, starts) => {
  commands.requestUnderstand.mockReturnValue(new Promise(() => undefined));
  commands.walkStart.mockReturnValue(new Promise(() => undefined));
  const onSent = vi.fn();
  // The box gives the words of the queue only when it knows what belongs to them.
  const ways = (isKnown: boolean) => <Ways project={trusted} onText={vi.fn()} text={text} isKnown={isKnown} sendNow={isKnown ? text : null} onSent={onSent} mode={mode} planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />;
  const { rerender } = render(ways(false), { wrapper: Around });
  await userEvent.click(await screen.findByRole("button", { name: /^(Do it|Continue|Get the answer)$/ }));
  rerender(ways(true));
  await waitFor(() => expect(commands.requestUnderstand.mock.calls.length + commands.walkStart.mock.calls.length).toBeGreaterThan(0));
  await new Promise((done) => setTimeout(done, 50));
  expect(commands.requestUnderstand).toHaveBeenCalledTimes(reads);
  expect(commands.walkStart).toHaveBeenCalledTimes(starts);
  expect(onSent).toHaveBeenCalled();
});

it("keeps the changed prompt until the plan has begun", async () => {
  commands.requestUnderstand.mockResolvedValue(change("Rewrite it"));
  const onPlan = vi.fn();
  renderWithProviders(<Ways project={trusted} onText={vi.fn()} text="Rewrite the whole project" planLabel="Plan it" disabled={false} onPlan={onPlan} onBegun={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
  await userEvent.click(await screen.findByRole("button", { name: "Show the whole prompt" }));
  const prompt = screen.getByRole("textbox", { name: "The whole prompt" });
  await userEvent.type(prompt, " in Kotlin");
  await userEvent.click(screen.getByRole("button", { name: "Plan it" }));
  expect(onPlan).toHaveBeenCalledWith("Rewrite the whole project in Kotlin", expect.any(Function));
  // The user can still say no to the trust, or the start can fail.
  expect(prompt).toHaveValue("Rewrite the whole project in Kotlin");
  act(() => (onPlan.mock.calls[0]![1] as () => void)());
  expect(screen.queryByRole("textbox", { name: "The whole prompt" })).toBeNull();
});

it("names Ctrl+Enter only at the button that it presses", async () => {
  commands.requestUnderstand.mockResolvedValue(asks);
  renderWithProviders(<Ways project={trusted} onText={vi.fn()} text={text} planLabel="Plan it" disabled={false} onPlan={vi.fn()} onBegun={vi.fn()} />);
  expect((await screen.findByRole("button", { name: "Continue" })).closest("span[title]")).toHaveAttribute("title", "Ctrl+Enter");
  await userEvent.click(screen.getByRole("button", { name: "Continue" }));
  await screen.findByRole("button", { name: "Answer" });
  expect(document.querySelector('[title="Ctrl+Enter"]')).toBeNull();
});
