import { useIsMutating, useMutation, useMutationState, useQuery, useQueryClient, type MutationStatus, type QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { commands, type InboxDrop, type OpenDrop, type ProjectLibraryState, type ProposalDraft, type ProposalState } from "@/bindings";
import { errorMessage, isAppError } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useIsHere } from "@/lib/useIsHere";
import { listenForReading, useInboxStore } from "@/stores/inbox";
import { qk } from "./keys";
import { applyLibrary, type ApplyResult } from "./library";

/** How often to look again while something is read that this window did not start. */
const AGAIN_MS = 3000;

const say = (error: unknown) => void toast.error(errorMessage(error));

/** Everything in the Inbox of a workspace, newest first. */
export function useInbox(workspaceId: string) {
  return useQuery({
    queryKey: qk.inboxList(workspaceId),
    queryFn: () => commands.inboxList(workspaceId),
    refetchInterval: ({ state }) => (state.data?.some((e) => e.reading) ? AGAIN_MS : false),
  });
}

/** One drop with its proposals, beside the library as it is now. */
export function useInboxDrop(dropId: string) {
  return useQuery({
    queryKey: qk.inboxDrop(dropId),
    queryFn: () => commands.inboxOpen(dropId),
    refetchInterval: ({ state }) => (state.data?.entry.reading ? AGAIN_MS : false),
    // The library can change on every other screen, and what is shown here depends on it.
    staleTime: 0,
  });
}

/** Keeps a text and files, empties the box and lets Claude Code read them, also when the user has left the screen. */
export function useAddToInbox(workspaceId: string) {
  const qc = useQueryClient();
  const read = useReadDrop();
  const isHere = useIsHere();
  return useMutation({
    mutationKey: qk.inboxAdding(workspaceId),
    mutationFn: ({ text, paths }: { text: string; paths: string[] }) => commands.inboxAdd(workspaceId, text, paths),
    onSuccess: (added) => {
      void qc.invalidateQueries({ queryKey: qk.inboxList(workspaceId) });
      // A folder that is a setup goes to the Library, and only the screen can open that.
      if (added.kind === "setup") return;
      useInboxStore.getState().write(workspaceId, { text: "", paths: [] });
      read.mutate(added.drop_id);
    },
    onError: (e) => {
      if (!isHere.current) say(e);
    },
  });
}

/** Whether something is added now, also when that began before this screen was opened. */
export const useIsAdding = (workspaceId: string): boolean => useIsMutating({ mutationKey: qk.inboxAdding(workspaceId) }) > 0;

/** Keeps what the user wants to change in the library, and lets Claude Code propose the change. */
export function useWish(workspaceId: string) {
  const qc = useQueryClient();
  const read = useReadDrop();
  const isHere = useIsHere();
  return useMutation({
    mutationFn: ({ text, itemId }: { text: string; itemId: string | null }) => commands.inboxWish(workspaceId, text, itemId),
    onSuccess: ({ dropped }) => {
      useInboxStore.getState().setWish(workspaceId, "");
      read.mutate(dropped.id);
      void qc.invalidateQueries({ queryKey: qk.inboxList(workspaceId) });
    },
    onError: (e) => {
      if (!isHere.current) say(e);
    },
  });
}

/** Lets Claude Code read the library itself, or gives the entry of the Inbox that waits already. */
export function useAlign(workspaceId: string) {
  const qc = useQueryClient();
  const read = useReadDrop();
  return useMutation({
    mutationKey: qk.inboxAligning(workspaceId),
    mutationFn: () => commands.inboxAlign(workspaceId),
    onSuccess: ({ dropped, reading }) => {
      if (dropped.state === "unread" && !reading) read.mutate(dropped.id);
    },
    onError: say,
    onSettled: () => qc.invalidateQueries({ queryKey: qk.inboxList(workspaceId) }),
  });
}

/** Whether {@link useAlign} is at work, on any screen. */
export const useIsAligning = (workspaceId: string): boolean => useIsMutating({ mutationKey: qk.inboxAligning(workspaceId) }) > 0;

/** Lets Claude Code read a drop. It goes on when the user leaves the screen. */
export function useReadDrop() {
  const qc = useQueryClient();
  return useMutation({
    mutationKey: qk.inboxReading,
    // Why it failed must still be there when the user comes back much later.
    gcTime: Infinity,
    mutationFn: async (dropId: string) => {
      await listenForReading();
      return commands.inboxRead(dropId);
    },
    onMutate: (dropId) => useInboxStore.getState().startRun(dropId),
    onSuccess: (read) => sayRead(read),
    onError: (error, dropId) => {
      if (isAppError(error) && error.code === "cancelled") return;
      if (useInboxStore.getState().open !== dropId) toast.error(`Something in the Inbox could not be read. ${errorMessage(error)}`);
    },
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: qk.budget });
      return qc.invalidateQueries({ queryKey: qk.inbox });
    },
  });
}

/** For somebody who went on to another screen. */
function sayRead({ id, name, kind, proposals }: InboxDrop) {
  if (useInboxStore.getState().open === id) return;
  const nothing = kind === "dropped" ? "nothing worth keeping" : "nothing to change";
  toast.success(proposals > 0 ? `${name}: ${plural(proposals, "proposal")} to review in the Inbox.` : `${name}: ${nothing}.`);
}

/** The last reading of a drop that this window began. Nothing before the first one. */
export function useReading(dropId: string): { status: MutationStatus; error: unknown } | undefined {
  const all = useMutationState({
    filters: { mutationKey: qk.inboxReading, predicate: (m) => m.state.variables === dropId },
    select: ({ state: { status, error } }) => ({ status, error: error as unknown }),
  });
  return all.at(-1);
}

/** Stops the reading of a drop. */
export function useStopReading(dropId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => commands.inboxCancel(dropId),
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.inbox }),
  });
}

/** Deletes a drop with its proposals. What was applied stays. */
export function useDeleteDrop() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id }: InboxDrop) => commands.inboxDelete(id),
    onSuccess: (_, { id }) => {
      // Nobody can go on with an edit of a proposal that is gone.
      for (const { proposal } of qc.getQueryData<OpenDrop>(qk.inboxDrop(id))?.review.proposals ?? []) useInboxStore.getState().setEdit(proposal.id, undefined);
      qc.removeQueries({ queryKey: qk.inboxDrop(id) });
    },
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: (_data, _error, { workspace_id }) => qc.invalidateQueries({ queryKey: qk.inboxList(workspace_id) }),
  });
}

/** Shows a drop as a command gave it back, everywhere. */
async function show(qc: QueryClient, open: OpenDrop) {
  const { id, workspace_id } = open.entry.dropped;
  // An older answer that is still on its way must not come after this one.
  await qc.cancelQueries({ queryKey: qk.inboxDrop(id) });
  qc.setQueryData(qk.inboxDrop(id), open);
  void qc.invalidateQueries({ queryKey: qk.inboxList(workspace_id) });
}

/**
 * What the user does with the proposals of a drop. One thing after the other, so that the last answer is the newest.
 * What fails is always said here: the user can have left the screen.
 */
function useChange<V>(dropId: string, run: (input: V) => Promise<OpenDrop>) {
  const qc = useQueryClient();
  return useMutation({
    scope: { id: `inbox-${dropId}` },
    mutationFn: run,
    onSuccess: (open) => show(qc, open),
    onError: (e) => {
      say(e);
      void qc.invalidateQueries({ queryKey: qk.inboxDrop(dropId) });
    },
  });
}

/** Accepts or rejects a proposal, or opens it again. */
export const useDecide = (dropId: string) =>
  useChange(dropId, ({ id, decision }: { id: string; decision: ProposalState }) => commands.inboxDecide(id, decision));

/** Accepts every open proposal that fits the library and starts no program. */
export const useAcceptAll = (dropId: string) => useChange(dropId, () => commands.inboxAcceptAll(dropId));

/** Keeps a proposal as the user changed it, and forgets the edit. The form says why it failed, as long as it is there. */
export function useEditProposal(dropId: string, id: string) {
  const qc = useQueryClient();
  const isHere = useIsHere();
  return useMutation({
    mutationKey: qk.inboxSaving(id),
    scope: { id: `inbox-${dropId}` },
    mutationFn: (draft: ProposalDraft) => commands.inboxEdit(id, draft),
    onSuccess: async (open, draft) => {
      await show(qc, open);
      const { edits, setEdit } = useInboxStore.getState();
      // What was typed meanwhile is not saved yet.
      if (edits[id] === draft) setEdit(id, undefined);
    },
    onError: (e) => {
      if (!isHere.current) say(e);
      void qc.invalidateQueries({ queryKey: qk.inboxDrop(dropId) });
    },
  });
}

/** Whether an edit of a proposal is saved now, also when its form was closed and opened meanwhile. */
export const useIsSaving = (id: string): boolean => useIsMutating({ mutationKey: qk.inboxSaving(id) }) > 0;

/** What came of taking the accepted proposals over. */
export interface AppliedDrop {
  /** What each project said. Empty when no file was to be written. */
  results: ApplyResult[];
}

/**
 * Takes the accepted proposals over as one change, and then writes the library into projects. `stamp` is that of the
 * review that the user saw, and each project has its own. Both go on when the user leaves the screen.
 */
export function useApplyDrop(dropId: string) {
  const qc = useQueryClient();
  const isHere = useIsHere();
  return useMutation({
    scope: { id: `inbox-${dropId}` },
    mutationFn: async ({ stamp, projects }: { stamp: string; projects: ProjectLibraryState[] }): Promise<AppliedDrop> => {
      const open = await commands.inboxApply(dropId, stamp);
      const results = await applyLibrary(projects.map((project) => ({ project, replace: [] })));
      await show(qc, open);
      return { results };
    },
    onSuccess: ({ results }) => {
      if (isHere.current) return;
      const failed = results.filter((r) => r.error);
      for (const { name, error } of failed) toast.error(`${name} was not written. ${error}`);
      if (failed.length === 0) toast.success("What you accepted is taken over.");
    },
    onError: (e) => {
      if (!isHere.current) toast.error(`Nothing was taken over. ${errorMessage(e)}`);
    },
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: ["task-drafts"] });
      void qc.invalidateQueries({ queryKey: qk.library });
      void qc.invalidateQueries({ queryKey: qk.links });
      return qc.invalidateQueries({ queryKey: qk.inbox });
    },
  });
}

/** Every project as it would be with the accepted proposals. It reads their folders each time it is opened. */
export function useInboxProjects(dropId: string, stamp: string) {
  return useQuery({
    queryKey: qk.inboxProjects(dropId, stamp),
    queryFn: () => commands.inboxProjects(dropId),
    staleTime: 0,
  });
}

/** One file of a project now, and with the accepted proposals. */
export function useInboxFile(dropId: string, { project_id, stamp }: ProjectLibraryState, path: string) {
  return useQuery({
    queryKey: qk.inboxFile(dropId, project_id, path, stamp),
    queryFn: () => commands.inboxFile(dropId, project_id, path),
  });
}

/** The work that a project was asked for in the Inbox. */
export function useTaskDrafts(projectId: string) {
  return useQuery({ queryKey: qk.taskDrafts(projectId), queryFn: () => commands.inboxTaskDrafts(projectId) });
}

/** Deletes the draft of a task. */
export function useDeleteTaskDraft(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => commands.inboxDeleteTaskDraft(id),
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.taskDrafts(projectId) }),
  });
}
