import { useMutation, useMutationState, useQuery, useQueryClient, type MutationStatus } from "@tanstack/react-query";
import { toast } from "sonner";
import { commands, type ChangeSet } from "@/bindings";
import { errorMessage, isAppError } from "@/lib/errors";
import { listenForChanges, useChangeStore } from "@/stores/changes";
import { qk } from "./keys";

/** How often to look again while something is planned that this window did not start. */
const AGAIN_MS = 3000;

/** The change sets of a workspace, newest first. */
export function useChanges(workspaceId: string) {
  return useQuery({
    queryKey: qk.changeList(workspaceId),
    queryFn: () => commands.changeList(workspaceId),
    refetchInterval: ({ state }) => (state.data?.some((e) => e.planning) ? AGAIN_MS : false),
  });
}

/** One change set. */
export function useChange(changeId: string) {
  return useQuery({
    queryKey: qk.change(changeId),
    queryFn: () => commands.changeGet(changeId),
    refetchInterval: ({ state }) => (state.data?.planning ? AGAIN_MS : false),
    // Links and projects can change on every other screen, and the plan depends on them.
    staleTime: 0,
  });
}

/** Whether a planned change set fits in the limits. `version` is the one that is shown. */
export function useChangeCheck({ id, version }: ChangeSet) {
  return useQuery({ queryKey: qk.changeCheck(id, version), queryFn: () => commands.changeCheck(id), staleTime: 0 });
}

/** What the user asked for. Without `id` it is new. */
export interface Described {
  id?: string;
  request: string;
  projectIds: string[];
}

/** Keeps the request and lets Claude Code plan it, also when the user has left the screen. */
export function useDescribeChange(workspaceId: string) {
  const qc = useQueryClient();
  const plan = usePlanChange();
  return useMutation({
    mutationFn: ({ id, request, projectIds }: Described) =>
      id ? commands.changeDescribe(id, request, projectIds) : commands.changeCreate(workspaceId, request, projectIds),
    onSuccess: (change) => {
      qc.setQueryData(qk.change(change.id), { change, planning: false });
      plan.mutate(change.id);
    },
  });
}

/** Lets Claude Code plan a change set. It goes on when the user leaves the screen. */
export function usePlanChange() {
  const qc = useQueryClient();
  return useMutation({
    mutationKey: qk.changePlanning,
    // Why it failed must still be there when the user comes back much later.
    gcTime: Infinity,
    mutationFn: async (changeId: string) => {
      await listenForChanges();
      return commands.changePlan(changeId);
    },
    onMutate: (changeId) => useChangeStore.getState().startRun(changeId),
    onSuccess: (change) => {
      qc.setQueryData(qk.change(change.id), { change, planning: false });
      if (useChangeStore.getState().open !== change.id) toast.success(`${change.title}: the plan waits for you on Home.`);
    },
    onError: (error, changeId) => {
      if (isAppError(error) && error.code === "cancelled") return;
      if (useChangeStore.getState().open !== changeId) toast.error(`A workspace task could not be planned. ${errorMessage(error)}`);
    },
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: qk.budget });
      return qc.invalidateQueries({ queryKey: qk.changes });
    },
  });
}

/** The last planning of a change set that this window began. Nothing before the first one. */
export function useChangePlanning(changeId: string): { status: MutationStatus; error: unknown } | undefined {
  const all = useMutationState({
    filters: { mutationKey: qk.changePlanning, predicate: (m) => m.state.variables === changeId },
    select: ({ state: { status, error } }) => ({ status, error: error as unknown }),
  });
  return all.at(-1);
}

/** Stops the planning of a change set. */
export function useStopChange(changeId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => commands.changeCancel(changeId),
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.changes }),
  });
}

/** Deletes a change set that is not approved. */
export function useDeleteChange() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id }: ChangeSet) => commands.changeDelete(id),
    onSuccess: (_, { id }) => {
      useChangeStore.getState().write(id, undefined);
      qc.removeQueries({ queryKey: qk.change(id) });
    },
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: (_data, _error, { workspace_id }) => qc.invalidateQueries({ queryKey: qk.changeList(workspace_id) }),
  });
}

/** Approves the plan that the user sees: every project that changes gets its task. */
export function useApproveChange() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, version }: ChangeSet) => commands.changeApprove(id, version),
    onSuccess: (change) => qc.setQueryData(qk.change(change.id), { change, planning: false }),
    onSettled: () => {
      const all = [qk.allProjects, qk.boards, qk.allWorkNow, qk.budget, qk.activities, qk.changes];
      return Promise.all(all.map((queryKey) => qc.invalidateQueries({ queryKey })));
    },
  });
}
