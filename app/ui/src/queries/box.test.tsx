import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { commands, type WalkView } from "@/bindings";
import { takeAsk } from "@/stores/talks";
import { useStartTalk } from "./box";

afterEach(() => vi.restoreAllMocks());

it("marks the first question before any page can show the talk, so that it is always asked", async () => {
  const view = { walk: { id: "w7", project_id: "p1", request: "Is a queue better?", steps: [], talk: [] }, verdict: null, why: [] } as unknown as WalkView;
  vi.spyOn(commands, "walkTalk").mockResolvedValue(view);
  const client = new QueryClient();
  client.setQueryData(["walk-thread", "w7"], []);
  client.setQueryData(["walks", "p1"], []);
  const seen: boolean[] = [];
  // A page that shows the talk reads it again as soon as it is told to.
  client.getQueryCache().subscribe((e) => e.type === "updated" && e.action.type === "invalidate" && seen.push(takeAsk("w7")));
  const { result } = renderHook(() => useStartTalk("p1"), { wrapper: ({ children }: { children: ReactNode }) => <QueryClientProvider client={client}>{children}</QueryClientProvider> });
  await act(() => result.current.mutateAsync("Is a queue better?"));
  expect(seen[0]).toBe(true);
});
