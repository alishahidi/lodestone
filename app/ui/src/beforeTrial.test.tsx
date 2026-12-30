import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { WorkNow } from "@/bindings";
import { LogStream, type LogLine } from "@/components/LogStream";
import { Markdown, MarkdownLine } from "@/components/Markdown";
import { WriteBox } from "@/components/WriteBox";
import { nextPlace } from "@/frame/ShortcutList";
import { shortcutOf } from "@/frame/shortcuts";
import { waitingIn } from "@/lib/waiting";
import { NewChangeScreen } from "@/screens/changes/ChangeScreen";
import { LiveScreen } from "@/screens/live/LiveScreen";
import { ProjectScreen } from "@/screens/project/ProjectScreen";
import { Decide } from "@/screens/project/task/Decide";
import { usePlanning } from "@/stores/planning";
import { aProject, aSummary, aTask, healthy } from "@/test/data";
import { choose } from "@/test/pick";
import { renderWithProviders } from "@/test/render";

const mocks = vi.hoisted(() => {
  const known: Record<string, ReturnType<typeof vi.fn>> = {};
  // Every command is there, and gives nothing until a test says otherwise.
  return new Proxy(known, { get: (all, name: string) => (all[name] ??= vi.fn().mockResolvedValue([])) });
});
const quiet = vi.hoisted(() => ({ listen: () => Promise.resolve(() => undefined) }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {}, tauriEvents: { dragEnter: quiet, dragLeave: quiet, dragDrop: quiet } }));

const nothing: WorkNow = { running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] };
const billing = aProject("p1", "w1", "billing-api", "paused");
const item = (n: number, change: object) => ({ task: aTask(n, { project_id: "p1", ...change }), project: "billing-api", run: null, reviews: [], unread: [], over_estimate: false, pausing: false, cancelling: false, circles: null });

beforeEach(() => {
  mocks.healthCheck!.mockResolvedValue(healthy);
  mocks.projectGet!.mockResolvedValue(billing);
  mocks.projectList!.mockResolvedValue([aSummary(billing), aSummary(aProject("p2", "w1", "web-app", "paused"))]);
  mocks.workNow!.mockResolvedValue(nothing);
  mocks.homeDir!.mockResolvedValue("/home/sam");
});

it("plans a request that was too large for one session", async () => {
  usePlanning.setState({ texts: { p1: "Also this" } });
  const task = aTask(1, { project_id: "p1", status: "needs_human", status_reason: "Too large: it needs three screens.", description: "Build a dashboard" });
  renderWithProviders(<Decide task={task} />, { path: "*" });
  await userEvent.click(screen.getByRole("button", { name: "Plan it" }));
  expect(usePlanning.getState().texts.p1).toBe("Also this\n\nBuild a dashboard");
});

it("completes the name of a file after @ in a workspace task, and says of which project it is", async () => {
  mocks.projectFilesLike!.mockImplementation(async (id: string) => (id === "p1" ? ["src/Rate.java"] : ["src/rate.ts"]));
  renderWithProviders(<NewChangeScreen />, { route: "/w/w1/changes/new", path: "/w/:ws/changes/new" });
  const box = await screen.findByLabelText<HTMLTextAreaElement>("What should change across your projects?");
  await userEvent.type(box, "Change @rat");
  const files = await screen.findByRole("list", { name: "Files of the projects" });
  await userEvent.click(within(files).getByRole("button", { name: /src\/rate\.ts/ }));
  expect(box.value).toBe("Change @src/rate.ts (web-app) ");
});

it("shows on Live what is with the user, and the sessions they started themselves", async () => {
  mocks.workNow!.mockResolvedValue({ ...nothing, with_you: [item(4, { status: "with_you" })] });
  const tokens = { input: 1000, output: 500, cache_write: 500, cache_read: 90_000 };
  mocks.ownSessions!.mockResolvedValue([
    { id: "a", folder: "/home/sam/web-app", guarded: false, started_at: 0, tokens },
    { id: "b", folder: "/home/sam/ops", guarded: true, started_at: 1, tokens: null },
  ]);
  renderWithProviders(<LiveScreen />, { route: "/w/w1/live", path: "/w/:ws/live" });
  const mine = await screen.findByRole("region", { name: "With you" });
  expect(within(mine).getByRole("link", { name: "BIL-4" })).toBeInTheDocument();
  expect(within(mine).getByRole("button", { name: "Give it back" })).toBeInTheDocument();
  const own = within(await screen.findByRole("region", { name: "Your own sessions" })).getAllByRole("listitem");
  expect(own[0]).toHaveTextContent(/no guard.*2k tokens, and 90k from the cache/i);
  expect(own[1]).toHaveTextContent(/opsguard.*tokens not known/);
});

it("gives every box the direction of its words, and code its own", () => {
  renderWithProviders(
    <>
      <WriteBox aria-label="Words" value="یک صفحه بساز" onChange={() => undefined} />
      <MarkdownLine text="تابع `rate()` را درست کن" />
    </>,
  );
  expect(screen.getByLabelText("Words")).toHaveAttribute("dir", "auto");
  expect(screen.getByText("rate()")).toHaveAttribute("dir", "ltr");
});

it("gives a whole list and a table the direction of their words", () => {
  renderWithProviders(<Markdown text={"1. `rename` نام را عوض می‌کند\n\n| نام | کار |\n| --- | --- |\n| یک | دو |"} />);
  expect(screen.getByRole("list")).toHaveAttribute("dir", "auto");
  expect(screen.getByRole("table")).toHaveAttribute("dir", "auto");
});

it("searches and filters the log, and shows all of a long line", async () => {
  // This browser has no layout, and a log shows only the lines that have room.
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
  const line = (id: string, kind: string, text: string): LogLine => ({ id, time: "14:02", kind, text });
  const long = `${"x".repeat(700)} the end`;
  const lines = [line("0", "mcp__lodestone__add_note", "No issue number"), line("1", "Claude", "See https://example.com/a."), line("2", "Bash", "cargo test"), line("3", "failed", long)];
  renderWithProviders(<LogStream tools lines={lines} style={{ height: 400 }} />);
  const log = screen.getByRole("log");
  expect(await within(log).findByText("add note")).toHaveAttribute("title", "mcp__lodestone__add_note");
  await userEvent.click(await within(log).findByRole("button", { name: "https://example.com/a" }));
  expect(mocks.linkOpen).toHaveBeenCalledWith("https://example.com/a");
  expect(log).not.toHaveTextContent("the end");
  await userEvent.click(within(log).getByRole("button", { name: "Show all of it" }));
  expect(log).toHaveTextContent("the end");
  await choose(screen.getByLabelText("Lines of the log"), "Only errors");
  expect(log).not.toHaveTextContent("cargo test");
  await choose(screen.getByLabelText("Lines of the log"), "Everything");
  await userEvent.type(screen.getByLabelText("Search in the log"), "CARGO");
  expect(screen.getByText("1 of 4 lines")).toBeInTheDocument();
  expect(log).toHaveTextContent("cargo test");
});

it("has a tab or a place for every address of a project from before", async () => {
  const tabs = { overview: "Overview", requests: "Requests", plan: "Plan", budget: "Usage", reports: "Usage", library: "Library" };
  for (const [view, tab] of Object.entries(tabs)) {
    const { unmount } = renderWithProviders(<ProjectScreen />, { route: `/p/p1/${view}`, path: "/p/:id/:tab?" });
    const all = within(await screen.findByRole("tablist", { name: "billing-api" }));
    expect(all.getAllByRole("tab").map((t) => t.textContent)).toEqual(["Overview", "Requests", "Plan", "Usage", "Library", "Settings"]);
    expect(all.getByRole("tab", { name: tab })).toHaveAttribute("aria-selected", "true");
    unmount();
  }
  const places = { docs: "Documents", code: "Code", branches: "Branches", roadmap: "Board", board: "Board", graph: "Board", settings: "Settings" };
  for (const [view, place] of Object.entries(places)) {
    const { unmount } = renderWithProviders(<ProjectScreen />, { route: `/p/p1/${view}`, path: "/p/:id/:tab?" });
    expect(await screen.findByRole("heading", { level: 1, name: place }), view).toBeInTheDocument();
    unmount();
  }
});

it("knows the shortcuts, and goes from one thing that needs the user to the next", () => {
  const press = (key: string, more: object = {}) => shortcutOf({ key, ctrlKey: true, metaKey: false, altKey: false, shiftKey: false, ...more });
  expect([press("k"), press("j"), press("N", { shiftKey: true }), press("P", { shiftKey: true }), press("/")]).toEqual(["search", "next", "request", "pause", "list"]);
  expect([press("n"), press("j", { ctrlKey: false }), press("j", { altKey: true })]).toEqual([null, null, null]);
  const work = { ...nothing, needs_you: [item(1, { status: "failed" }), item(2, { status: "failed" })], plans: [{ id: "p2", name: "web-app", since: 1 }] };
  const waiting = waitingIn(work);
  const [first, second, third] = ["/p/p1/board?task=t1", "/p/p1/board?task=t2", "/p/p2/plan"];
  expect([nextPlace(waiting, "/w/w1"), nextPlace(waiting, first!), nextPlace(waiting, second!), nextPlace(waiting, third!)]).toEqual([first, second, third, first]);
  expect(nextPlace([], "/w/w1")).toBeNull();
});
