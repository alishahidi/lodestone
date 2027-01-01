import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderHook } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import type { NewWalk, Understood } from "@/bindings";
import type { OtherMerge } from "@/screens/project/OtherMerges";
import { aProject } from "@/test/data";
import { useStartWalk } from "./walks";

const { commands } = vi.hoisted(() => ({ commands: { walkStart: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands, events: {} }));
beforeEach(() => {
  vi.resetAllMocks();
  commands.walkStart.mockResolvedValue({ walk: { id: "w1", project_id: "p1", request: "merge", state: "running", steps: [], talk: [] }, verdict: null, why: [] });
});

it("does not keep that a project is not changed when it gets the merge too", async () => {
  const understood: Understood = {
    kind: "pull", place: "current", branch: null, gives: "", question: null,
    steps: [{ step: "get", words: "Bring staging in", quote: "merge staging", branch: "staging" }],
    projects: ["billing-config", "web-app"].map((name) => ({ name, changes: true, why: "It is named." })),
  };
  const other = (name: string, into: string | undefined): OtherMerge => ({ project: aProject(name, "w1", name), from: "staging", into, options: [] });
  const client = new QueryClient();
  const { result } = renderHook(() => useStartWalk("p1"), { wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider> });
  await result.current.mutateAsync({ request: "merge", typed: "", understood, way: "normal", ends: null, others: [other("billing-config", "develop"), other("web-app", undefined)] });
  const own = commands.walkStart.mock.calls[0]?.[0] as NewWalk;
  expect(own.understood.projects?.map((p) => [p.name, p.changes])).toEqual([["billing-config", false], ["web-app", true]]);
});
