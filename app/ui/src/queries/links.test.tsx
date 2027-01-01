import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import { aProject } from "@/test/data";
import { useBreaks, useDetectLinks, useFirstLook, useLinkCalls } from "./links";

const { commands } = vi.hoisted(() => ({ commands: { linkList: vi.fn(), linkCalls: vi.fn(), linkLook: vi.fn(), linkDetect: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands, events: {} }));

const link = (id: string, from_id: string, to_id: string) => ({ id, from_id, to_id, kind: "api" });
let client: QueryClient;
const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>;

beforeEach(() => {
  vi.resetAllMocks();
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  commands.linkLook.mockResolvedValue([]);
});

it("looks once at the links that nobody looked at yet", async () => {
  commands.linkList.mockResolvedValue([link("l1", "p1", "p2"), link("l2", "p1", "p3"), link("l3", "p4", "p2")]);
  commands.linkCalls.mockResolvedValue([{ link_id: "l3", calls: [], looked_at: 1 }]);
  const { rerender } = renderHook(() => useFirstLook("w1"), { wrapper });
  await waitFor(() => expect(commands.linkCalls).toHaveBeenCalledTimes(2));
  expect(commands.linkLook.mock.calls).toEqual([["p1"]]);
  // One that cannot be read is not tried without an end.
  rerender();
  await client.invalidateQueries();
  expect(commands.linkLook).toHaveBeenCalledTimes(1);
});

it("shows the uses anew after the projects were looked through, also in the warning before a commit", async () => {
  const call = { name: "/rates", place: "a.ts:1", there: null, state: "missing", words: "" };
  commands.linkCalls.mockResolvedValue([{ link_id: "l1", calls: [call], looked_at: 1 }]);
  commands.linkLook.mockResolvedValue([{ link_id: "l1", calls: [call], looked_at: 1 }]);
  commands.linkDetect.mockResolvedValue({ found: [], notes: [] });
  const { result } = renderHook(() => ({ calls: useLinkCalls("w1"), breaks: useBreaks(aProject("p1", "w1", "billing-api"), "same"), detect: useDetectLinks("w1") }), { wrapper });
  await waitFor(() => expect(result.current.breaks.data).toHaveLength(1));
  // The other project was corrected. The files of this one are as before.
  commands.linkCalls.mockResolvedValue([{ link_id: "l1", calls: [], looked_at: 2 }]);
  commands.linkLook.mockResolvedValue([{ link_id: "l1", calls: [], looked_at: 2 }]);
  await result.current.detect.mutateAsync();
  await waitFor(() => expect(result.current.breaks.data).toEqual([]));
  expect(result.current.calls.data?.[0]?.calls).toEqual([]);
});
