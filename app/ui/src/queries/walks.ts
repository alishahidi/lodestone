import { useEffect } from "react";
import { useIsMutating, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { commands, events, type TaskWay, type Understood, type WalkView } from "@/bindings";
import { useBranches } from "@/stores/branches";
import { usePlanning } from "@/stores/planning";
import { refreshWork } from "./hooks";
import type { OtherMerge } from "@/screens/project/OtherMerges";
import { qk } from "./keys";

/** Puts what is known about a request in its page and in the list. */
function keep(qc: QueryClient, view: WalkView) {
  const { id, project_id } = view.walk;
  qc.setQueryData(qk.walk(id), view);
  qc.setQueryData<WalkView[]>(qk.walks(project_id), (all) => {
    if (!all) return all;
    return all.some((v) => v.walk.id === id) ? all.map((v) => (v.walk.id === id ? view : v)) : [view, ...all];
  });
}

/** Hears of every step of every request, on all screens. */
export function useFollowWalks() {
  const qc = useQueryClient();
  useEffect(() => {
    const heard = events.walkChanged.listen(({ payload: { view } }) => {
      keep(qc, view);
      void qc.invalidateQueries({ queryKey: ["walks", "open"] });
      void qc.invalidateQueries({ queryKey: ["walks", "recent"] });
      // A step that ended can have changed the branch, the folder or a task.
      void refreshWork(qc, view.walk.project_id);
    });
    // Without it the page still reads the request again by itself.
    heard.catch(() => undefined);
    return () => void heard.then((stop) => stop()).catch(() => undefined);
  }, [qc]);
}

/** The requests of a project, the newest first. */
export function useWalks(projectId: string) {
  return useQuery({ queryKey: qk.walks(projectId), queryFn: () => commands.walkList(projectId) });
}

/** The requests of all projects of a workspace that are not over. */
export function useOpenWalks(workspaceId: string) {
  return useQuery({ queryKey: qk.openWalks(workspaceId), queryFn: () => commands.walkOpen(workspaceId), enabled: Boolean(workspaceId) });
}

/** One request. While it is worked on it is read again now and then, in case an event was missed. */
export function useWalk(id: string) {
  return useQuery({
    queryKey: qk.walk(id),
    queryFn: () => commands.walkGet(id),
    refetchInterval: ({ state }) => (state.data?.walk.state === "running" ? 3000 : false),
  });
}

/** Starts a request with all its steps. `typed` is what stands in the box. */
export function useStartWalk(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ request, understood, way, others = [] }: { request: string; typed: string; understood: Understood; way: TaskWay; others?: OtherMerge[] }) => {
      // Each project has its own merge, with its own tests and its own click. They begin first, so that a problem is seen here.
      const steps = understood.steps.filter((s) => s.step === "get");
      for (const { project, into } of others) {
        if (into) await commands.walkStart(project.id, request, { ...understood, kind: "pull", steps, place: "named", branch: into, projects: [], uses: [], document: null, question: null }, way, null);
      }
      return commands.walkStart(projectId, request, understood, way, useBranches.getState().chosen[projectId] ?? null);
    },
    onSuccess: (view, { typed }) => {
      useBranches.getState().choose(projectId, undefined);
      if (usePlanning.getState().texts[projectId] === typed) usePlanning.getState().clearText(projectId);
      keep(qc, view);
      void qc.invalidateQueries({ queryKey: ["walks", "open"] });
    },
  });
}

/** What the user does with a request that is there. It is read again after each. */
export function useWalkAction(id: string, projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (act: "go on" | "sure" | "stop" | "leave out" | "did it") => {
      if (act === "stop") return commands.walkStop(id);
      if (act === "leave out") return commands.walkLeaveOut(id);
      if (act === "did it") return commands.walkDidIt(id);
      return commands.walkGoOn(id, act === "sure");
    },
    onSettled: () => Promise.all([qc.invalidateQueries({ queryKey: qk.walk(id) }), qc.invalidateQueries({ queryKey: qk.walks(projectId) }), qc.invalidateQueries({ queryKey: ["walks", "open"] })]),
  });
}

/** Forgets a request. What it did stays. */
export function useDeleteWalk(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => commands.walkDelete(id),
    onSuccess: (_, id) => {
      qc.setQueryData<WalkView[]>(qk.walks(projectId), (all) => all?.filter((v) => v.walk.id !== id));
      void qc.invalidateQueries({ queryKey: ["walks", "recent"] });
      return qc.invalidateQueries({ queryKey: ["walks", "open"] });
    },
  });
}

/** Asks something about a request. Nothing changes. */
export function useAskWalk(id: string) {
  const qc = useQueryClient();
  return useMutation({ mutationKey: ["walk-ask", id], mutationFn: (question: string) => commands.walkAsk(id, question), onSuccess: (view) => keep(qc, view) });
}

/** Whether a question about a request is being answered, also when its page was left and opened again. */
export const useIsAsking = (id: string) => useIsMutating({ mutationKey: ["walk-ask", id] }) > 0;
