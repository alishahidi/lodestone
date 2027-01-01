import { useMutation, useMutationState, useQuery, useQueryClient, type Mutation, type MutationStatus, type QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { commands, type ChangeSet, type PlannedTask, type ReviewedWork } from "@/bindings";
import { errorMessage, isAppError } from "@/lib/errors";
import { isActive } from "@/lib/tasks";
import { listenForChanges, useChangeStore } from "@/stores/changes";
import { qk } from "./keys";

/** How something went that this window began. */
interface Tried {
  status: MutationStatus;
  error: unknown;
}

const tried = ({ state: { status, error } }: Mutation): Tried => ({ status, error });

/** How often to look again while something is planned that this window did not start. */
const AGAIN_MS = 3000;

/** The change sets of a workspace, newest first. */
export function useChanges(workspaceId: string) {
  return useQuery({
    queryKey: qk.changeList(workspaceId),
    queryFn: () => commands.changeList(workspaceId),
    enabled: workspaceId !== "",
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
      plan.mutate({ changeId: change.id });
    },
  });
}

/** Which change set is planned. With a `wish` the plan that is there is changed. */
interface ToPlan {
  changeId: string;
  wish?: string;
}

/** Lets Claude Code plan a change set, or change its plan. It goes on when the user leaves the screen. */
export function usePlanChange() {
  const qc = useQueryClient();
  return useMutation({
    mutationKey: qk.changePlanning,
    // Why it failed must still be there when the user comes back much later.
    gcTime: Infinity,
    mutationFn: async ({ changeId, wish }: ToPlan) => {
      await listenForChanges();
      return wish === undefined ? commands.changePlan(changeId) : commands.changeRevise(changeId, wish);
    },
    onMutate: ({ changeId }) => useChangeStore.getState().startRun(changeId),
    onSuccess: (change, { wish }) => {
      // What did not work stays in its field, to be sent again.
      if (wish !== undefined) useChangeStore.getState().setWish(change.id, undefined);
      qc.setQueryData(qk.change(change.id), { change, planning: false });
      if (useChangeStore.getState().open !== change.id) toast.success(`${change.title}: the plan waits for you on the Overview.`);
    },
    onError: (error, { changeId }) => {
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
export function useChangePlanning(changeId: string): Tried | undefined {
  const filters = { mutationKey: qk.changePlanning, predicate: (m: Mutation) => (m.state.variables as ToPlan | undefined)?.changeId === changeId };
  return useMutationState({ filters, select: tried }).at(-1);
}

/** Changes the part of one project by hand. */
export function useEditPart({ id, version }: ChangeSet, projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ title, description, tags, size, scope_paths, context_files, acceptance_criteria, token_estimate }: PlannedTask) =>
      commands.changeEditPart(id, version, projectId, { title, description, tags, size, scope_paths, context_files, acceptance_criteria, token_estimate }),
    onSuccess: (change) => qc.setQueryData(qk.change(change.id), { change, planning: false }),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.changes }),
  });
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

/** Reads again everything that shows the tasks of a change set. */
function refreshTasks(qc: QueryClient) {
  const all = [qk.allProjects, qk.boards, qk.tasks, qk.allWorkNow, qk.budget, qk.activities, qk.changes];
  return Promise.all(all.map((queryKey) => qc.invalidateQueries({ queryKey })));
}

/** Approves the plan that the user sees: every project that changes gets its task. With `start` they start at once. */
export function useApproveChange({ id, version }: ChangeSet) {
  const qc = useQueryClient();
  const start = useStartChange(id);
  return useMutation<ChangeSet, Error, { start: boolean; branch: string | null }>({
    mutationFn: (v) => commands.changeApprove(id, version, v.branch),
    onSuccess: (change, v) => {
      qc.setQueryData(qk.change(change.id), { change, planning: false });
      if (v.start) start.mutate();
    },
    onSettled: () => refreshTasks(qc),
  });
}

/** Starts the tasks of a change set in all its projects, or goes on with them. Every screen knows the last try: see {@link useChangeStart}. */
export function useStartChange(changeId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationKey: qk.changeStarting(changeId),
    mutationFn: () => commands.changeStart(changeId),
    onSettled: () => refreshTasks(qc),
  });
}

/** The last try to start the tasks of a change set. Nothing before the first one. */
export function useChangeStart(changeId: string): Tried | undefined {
  return useMutationState({ filters: { mutationKey: qk.changeStarting(changeId) }, select: tried }).at(-1);
}

/** Checks the projects of a change set together. */
export function useCheckTogether(changeId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => commands.changeCheckTogether(changeId),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.changeWork(changeId) }),
  });
}

/** Decides about work of a change set. The screen shows why it did not go. */
function useDecideWork<T>(decide: (what: T) => Promise<ChangeSet>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: decide,
    onSuccess: (change) => qc.setQueryData(qk.change(change.id), { change, planning: false }),
    onSettled: () => Promise.all([refreshTasks(qc), qc.invalidateQueries({ queryKey: qk.messages })]),
  });
}

/** Approves the work of these projects as it is on the screen. */
export const useApproveWork = (changeId: string) => useDecideWork((works: ReviewedWork[]) => commands.changeApproveWork(changeId, works));

/** Takes the work of one project out of its folder. */
export const useRollBack = (changeId: string) => useDecideWork((work: ReviewedWork) => commands.changeRollBack(changeId, work));

/** Puts the work of a project back that was rolled back. */
export const useBringBack = (changeId: string) => useDecideWork((projectId: string) => commands.changeBringBack(changeId, projectId));

/** How the work on each task of a change set goes. The tokens of what runs are read again and again. */
export function useChangeWork(changeId: string) {
  return useQuery({
    queryKey: qk.changeWork(changeId),
    queryFn: () => commands.changeWork(changeId),
    // They may have switched the branch in a terminal.
    refetchOnWindowFocus: true,
    refetchInterval: ({ state }) => (state.data?.checking || state.data?.items.some(({ task }) => isActive(task)) ? AGAIN_MS : false),
  });
}
