import { useEffect } from "react";
import { useIsMutating, useMutation, useQueries, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { commands, events, type TalkPlace, type TaskWay, type Understood, type WalkEnds, type WalkView } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { hasMerge } from "@/lib/walks";
import { useBranches } from "@/stores/branches";
import { usePlanning } from "@/stores/planning";
import { refreshWork } from "./hooks";
import type { OtherMerge } from "@/screens/project/OtherMerges";
import { qk } from "./keys";

/** Puts what is known about a request in its page and in the list. */
function keep(qc: QueryClient, view: WalkView) {
  const { id, project_id } = view.walk;
  qc.setQueriesData<WalkView[]>({ queryKey: ["walk-thread"] }, (all) => (all?.some((v) => v.walk.id === id) ? all.map((v) => (v.walk.id === id ? view : v)) : all));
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

const openWalksOptions = (workspaceId: string) => ({ queryKey: qk.openWalks(workspaceId), queryFn: () => commands.walkOpen(workspaceId), enabled: Boolean(workspaceId) });

/** The requests of all projects of a workspace that are not over. */
export function useOpenWalks(workspaceId: string) {
  return useQuery(openWalksOptions(workspaceId));
}

/** The same for several workspaces, in their order. */
export function useOpenWalksOf(workspaceIds: string[]) {
  return useQueries({ queries: workspaceIds.map(openWalksOptions) });
}

/** Every message of the talk that this one belongs to, in its order. */
export function useThread(id: string) {
  return useQuery({
    queryKey: qk.thread(id),
    queryFn: () => commands.walkThread(id),
    enabled: id !== "",
    refetchInterval: ({ state }) => (state.data?.some((v) => v.walk.state === "running") ? 3000 : false),
  });
}

/** Keeps the plan of a request in its talk. The plan itself is written as always. */
export function usePlanWalk(projectId: string, place: TalkPlace = {}) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (words: string) => commands.walkPlan(projectId, words, place),
    onSuccess: (view) => {
      keep(qc, view);
      void qc.invalidateQueries({ queryKey: ["walks"] });
      void qc.invalidateQueries({ queryKey: ["walk-thread"] });
    },
  });
}

/** Lets the tests run again, or Claude Code read the merge again. */
export function useRepeatStep(id: string, projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (step: number) => commands.walkRepeat(id, step),
    onSettled: () => Promise.all([["walk-thread"], qk.walks(projectId), ["walks", "open"]].map((queryKey) => qc.invalidateQueries({ queryKey }))),
  });
}

/** The user can check out another branch in a terminal while the card is there. */
const AGAIN_MS = 4000;

/** Which branch gets which one when this starts now, as the backend says it. `null` without a merge. */
export function useWalkEnds(projectId: string, understood: Understood | undefined) {
  const branch = useBranches((s) => s.chosen[projectId]) ?? null;
  const isMerge = understood !== undefined && hasMerge(understood);
  return useQuery({
    queryKey: qk.walkEnds(projectId, { steps: understood?.steps, place: understood?.place, named: understood?.branch, branch }),
    queryFn: () => (understood ? commands.walkEnds(projectId, understood, branch) : null),
    enabled: isMerge,
    staleTime: 0,
    refetchInterval: AGAIN_MS,
    refetchOnWindowFocus: true,
  });
}

/** Starts a request with all its steps. `typed` is what stands in the box. */
export function useStartWalk(projectId: string, place: TalkPlace = {}) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ request, understood, way, ends, others = [] }: { request: string; typed: string; understood: Understood; way: TaskWay; ends: WalkEnds | null; others?: OtherMerge[] }) => {
      const steps = understood.steps.filter((s) => s.step === "get");
      // What gets the merge too is changed from here, by a request of its own.
      const merged = others.filter((o) => o.into).map((o) => o.project.name);
      const mine: Understood = { ...understood, projects: understood.projects?.map((p) => (merged.includes(p.name) ? { ...p, changes: false } : p)) };
      // The own one begins first: when it is refused, nothing began anywhere, and Start can be pressed again.
      const own = await commands.walkStart({ project_id: projectId, request, understood: mine, way, branch: useBranches.getState().chosen[projectId] ?? null, ends, waits: false, place });
      // Each project has its own merge, with its own tests, its own click and its own talk.
      for (const { project, from, into } of others) {
        if (!into) continue;
        const only: Understood = { ...understood, kind: "pull", steps, place: "named", branch: into, projects: [], uses: [], document: null, question: null };
        try {
          await commands.walkStart({ project_id: project.id, request, understood: only, way, branch: null, ends: { from, into, is_new: false }, waits: true, place: {} });
        } catch (e) {
          // The words wait there, so that it can be begun again without the first one.
          const { texts, setText } = usePlanning.getState();
          const words = `Merge ${from} into ${into}`;
          const there = texts[project.id]?.trim();
          if (!there?.includes(words)) setText(project.id, there ? `${there}\n\n${words}` : words);
          toast.error(`${project.name} did not begin: ${errorMessage(e)} "${words}" waits in its box.`, { duration: Infinity, closeButton: true });
        }
      }
      return own;
    },
    onSuccess: (view, { typed }) => {
      useBranches.getState().choose(projectId, undefined);
      if (usePlanning.getState().texts[projectId] === typed) usePlanning.getState().clearText(projectId);
      keep(qc, view);
      void qc.invalidateQueries({ queryKey: qk.allAttached });
      void qc.invalidateQueries({ queryKey: ["walks", "open"] });
      void qc.invalidateQueries({ queryKey: ["walks", "recent"] });
      void qc.invalidateQueries({ queryKey: ["walk-thread"] });
    },
    onSettled: () => refreshWork(qc, projectId),
  });
}

/** What the user does with a request that is there. It is read again after each. */
export function useWalkAction(id: string, projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (act: "without the look" | "use here" | "go on" | "sure" | "stop" | "leave out" | "did it") => {
      if (act === "stop") return commands.walkStop(id);
      if (act === "without the look") return commands.walkSkipLook(id);
      if (act === "use here") return commands.walkUseHere(id);
      if (act === "leave out") return commands.walkLeaveOut(id);
      if (act === "did it") return commands.walkDidIt(id);
      return commands.walkGoOn(id, act === "sure");
    },
    // What is left out takes its task along, so the Board changes too.
    onSettled: (_, __, act) => Promise.all([qc.invalidateQueries({ queryKey: ["walk-thread"] }), qc.invalidateQueries({ queryKey: qk.walks(projectId) }), qc.invalidateQueries({ queryKey: ["walks", "open"] }), act === "leave out" && refreshWork(qc, projectId)]),
  });
}

/** After a talk went into the bin, came back or was deleted, every list is read again. */
const listsAgain = (qc: QueryClient) => Promise.all([qc.invalidateQueries({ queryKey: ["walks"] }), qc.invalidateQueries({ queryKey: ["walk-thread"] })]);

/** What is in the bin of a workspace, the last thing first. */
export function useBinned(workspaceId: string) {
  return useQuery({ queryKey: qk.binnedWalks(workspaceId), queryFn: () => commands.walkBinned(workspaceId), enabled: workspaceId !== "" });
}

/** Takes a talk out of the bin. */
export function usePutBackWalk() {
  const qc = useQueryClient();
  return useMutation({ mutationFn: (id: string) => commands.walkPutBack(id), onSettled: () => listsAgain(qc) });
}

/** Puts a whole talk into the bin, and says how to take it out again. */
export function useBinWalk() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => commands.walkBin(id),
    onSuccess: (_, id) => {
      const undo = () => void commands.walkPutBack(id).catch((e: unknown) => toast.error(errorMessage(e))).finally(() => void listsAgain(qc));
      toast("Put into the bin.", { action: { label: "Undo", onClick: undo } });
    },
    onError: (e) => toast.error(errorMessage(e)),
    onSettled: () => listsAgain(qc),
  });
}

/** Forgets a talk for good. What it did stays. */
export function useDeleteWalk() {
  const qc = useQueryClient();
  return useMutation({ mutationFn: (id: string) => commands.walkDelete(id), onSettled: () => listsAgain(qc) });
}

/** Asks something about a request. Nothing changes. */
export function useAskWalk(id: string) {
  const qc = useQueryClient();
  return useMutation({ mutationKey: ["walk-ask", id], mutationFn: (question: string) => commands.walkAsk(id, question), onSuccess: (view) => keep(qc, view) });
}

/** Whether a question about a request is being answered, also when its page was left and opened again. */
export const useIsAsking = (id: string) => useIsMutating({ mutationKey: ["walk-ask", id] }) > 0;
