import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { WalkState, WalkStep, WalkView } from "@/bindings";
import { usePlanning } from "@/stores/planning";
import { aProject, aSummary } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { RequestsScreen } from "./RequestsScreen";

const mocks = vi.hoisted(() => ({ walkRecent: vi.fn(), projectList: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const change: WalkStep = { kind: "change", state: "done", words: "", note: null, run_id: null, task_id: null, checks: [], files: [], commits: 0, safety: null };
const view = (id: string, request: string, state: WalkState, steps: WalkStep[], answer?: string): WalkView => ({
  walk: { id, project_id: "p1", request, state, steps, merge: null, way: "normal", branch: null, talk: answer ? [{ question: request, answer }] : [], created_at: 1, updated_at: 1 },
  verdict: null,
  why: [],
});
const show = () => renderWithProviders(<RequestsScreen />, { route: "/w/w1/requests", path: "/w/:ws/requests" });

beforeEach(() => {
  vi.resetAllMocks();
  usePlanning.setState({ texts: {} });
  mocks.projectList.mockResolvedValue([aSummary(aProject("p1", "w1", "billing-api"))]);
});

it("finds everything again: what waits, what is done, talks and words that were never sent", async () => {
  usePlanning.setState({ texts: { "home-w1": "Half of an idea", p1: "Another half" } });
  mocks.walkRecent.mockResolvedValue([view("a", "Merge staging", "needs_you", [change]), view("b", "Fix the login", "done", [change]), view("c", "Is a queue better?", "done", [], "No, a table is enough.")]);
  show();
  const group = (name: string) => within(screen.getByRole("region", { name }));
  expect(await screen.findByRole("link", { name: /Merge staging/ })).toHaveAttribute("href", "/p/p1/request/a");
  expect(group("Needs you").getAllByRole("link")).toHaveLength(1);
  expect(group("Done").getByRole("link")).toHaveTextContent("Fix the login");
  expect(group("Talks").getByRole("link")).toHaveTextContent("Is a queue better?");
  expect(group("Drafts").getByRole("link", { name: /Half of an idea/ })).toHaveAttribute("href", "/w/w1");
  expect(await group("Drafts").findByRole("link", { name: /Another half/ })).toHaveAttribute("href", "/p/p1");

  // It also looks into the answers.
  const find = screen.getByRole("searchbox", { name: "Find in your work" });
  await userEvent.type(find, "table is enough");
  expect(await screen.findByRole("region", { name: "Talks" })).toBeVisible();
  expect(screen.queryByRole("region", { name: "Done" })).toBeNull();
  await userEvent.clear(find);
  await userEvent.type(find, "zebra");
  expect(await screen.findByText('Nothing has "zebra".')).toBeVisible();
});

it("says what comes here while there is nothing, and what failed", async () => {
  mocks.walkRecent.mockResolvedValue([]);
  const { unmount } = show();
  expect(await screen.findByText(/also when it is done/)).toBeVisible();
  unmount();
  mocks.walkRecent.mockRejectedValue({ code: "storage", message: "The database is locked." });
  show();
  expect(await screen.findByText(/The database is locked/)).toBeVisible();
});
