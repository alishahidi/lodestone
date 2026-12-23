import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { expect, it, vi } from "vitest";
import type { Project, ProjectSettings } from "@/bindings";
import { aProject } from "@/test/data";
import { useProject, useProjectSettings } from "./hooks";

const mocks = vi.hoisted(() => ({ projectGet: vi.fn(), projectUpdateSettings: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

it("a read that began before a save and ends after it does not undo the save", async () => {
  let stored: Project = { ...aProject("p1", "w1", "billing-api"), settings: { max_attempts: 2, concurrency: 1 } as ProjectSettings };
  mocks.projectGet.mockImplementation(async () => stored);
  mocks.projectUpdateSettings.mockImplementation(async (_: string, settings: ProjectSettings) => (stored = { ...stored, settings }));
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  const { result } = renderHook(() => ({ project: useProject("p1"), save: useProjectSettings(stored) }), { wrapper });
  await waitFor(() => expect(result.current.project.data).toBeDefined());

  let late: (p: Project) => void = () => {};
  const old = stored;
  mocks.projectGet.mockImplementationOnce(() => new Promise((r) => (late = r)));
  void client.invalidateQueries({ queryKey: ["project", "p1"] });
  void result.current.project.refetch();
  await act(() => result.current.save.mutateAsync({ max_attempts: 5 }));
  await act(async () => late(old));
  await act(() => result.current.save.mutateAsync({ concurrency: 3 }));
  expect(stored.settings).toEqual({ max_attempts: 5, concurrency: 3 });
  await waitFor(() => expect(result.current.project.data?.settings).toEqual({ max_attempts: 5, concurrency: 3 }));
});
