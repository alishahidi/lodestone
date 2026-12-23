import { useMutation, useMutationState, useQuery, useQueryClient, type MutationStatus, type QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { commands, type InboxDrop, type OpenDrop, type ProjectLibraryState, type ProposalDraft, type ProposalState } from "@/bindings";
import { errorMessage, isAppError } from "@/lib/errors";
import { plural } from "@/lib/format";
import { listenForReading, useInboxStore } from "@/stores/inbox";
import { qk } from "./keys";
import { applyLibrary, type ApplyResult } from "./library";

/** How often to look again while something is read that this window did not start. */
const AGAIN_MS = 3000;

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

/** Keeps a text and files. Nobody reads them yet. */
export function useAddToInbox(workspaceId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ text, paths }: { text: string; paths: string[] }) => commands.inboxAdd(workspaceId, text, paths),
    onSuccess: () => void qc.invalidateQueries({ queryKey: qk.inboxList(workspaceId) }),
  });
}

/** The entry of the Inbox that stands for the library itself. Nobody has read it yet, or it waits for the user. */
export function useAlign(workspaceId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => commands.inboxAlign(workspaceId),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.inboxList(workspaceId) }),
  });
}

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
  const nothing = kind === "alignment" ? "nothing to change" : "nothing worth keeping";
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
    onSuccess: (_, { id }) => qc.removeQueries({ queryKey: qk.inboxDrop(id) }),
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: (_data, _error, { workspace_id }) => qc.invalidateQueries({ queryKey: qk.inboxList(workspace_id) }),
  });
}

/** Shows a drop as a command gave it back, everywhere. */
function show(qc: QueryClient, open: OpenDrop) {
  const { id, workspace_id } = open.entry.dropped;
  qc.setQueryData(qk.inboxDrop(id), open);
  void qc.invalidateQueries({ queryKey: qk.inboxList(workspace_id) });
}

/** What the user does with the proposals of a drop. One thing after the other, so that the last answer is the newest. */
function useChange<V>(dropId: string, run: (input: V) => Promise<OpenDrop>) {
  const qc = useQueryClient();
  return useMutation({
    scope: { id: `inbox-${dropId}` },
    mutationFn: run,
    onSuccess: (open) => show(qc, open),
    onError: () => void qc.invalidateQueries({ queryKey: qk.inboxDrop(dropId) }),
  });
}

/** Accepts or rejects a proposal, or opens it again. */
export const useDecide = (dropId: string) =>
  useChange(dropId, ({ id, decision }: { id: string; decision: ProposalState }) => commands.inboxDecide(id, decision));

/** Accepts every open proposal that fits the library and starts no program. */
export const useAcceptAll = (dropId: string) => useChange(dropId, () => commands.inboxAcceptAll(dropId));

/** Keeps a proposal as the user changed it. */
export const useEditProposal = (dropId: string) =>
  useChange(dropId, ({ id, draft }: { id: string; draft: ProposalDraft }) => commands.inboxEdit(id, draft));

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
  return useMutation({
    scope: { id: `inbox-${dropId}` },
    mutationFn: async ({ stamp, projects }: { stamp: string; projects: ProjectLibraryState[] }): Promise<AppliedDrop> => {
      const open = await commands.inboxApply(dropId, stamp);
      const results = await applyLibrary(projects.map((project) => ({ project, replace: [] })));
      show(qc, open);
      return { results };
    },
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: ["task-drafts"] });
      void qc.invalidateQueries({ queryKey: qk.library });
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
