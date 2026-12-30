import { useIsMutating, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { toast } from "sonner";
import { commands, type FoundLink, type LinkDraft, type Project, type ProjectLink } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useIsHere } from "@/lib/useIsHere";
import { useLinkNotes } from "@/stores/links";
import { qk } from "./keys";

/** Every link of a workspace, oldest first, with the status of the tasks that touch it. */
export function useLinks(workspaceId: string) {
  return useQuery({ queryKey: qk.linkList(workspaceId), queryFn: () => commands.linkList(workspaceId) });
}

/** The links that were found in the files and wait for the user. */
export function useFoundLinks(workspaceId: string) {
  return useQuery({ queryKey: qk.linkFound(workspaceId), queryFn: () => commands.linkFound(workspaceId) });
}

/** What stands behind each link: every use with its file and line. */
export function useLinkCalls(workspaceId: string) {
  return useQuery({ queryKey: qk.linkCalls(workspaceId), queryFn: () => commands.linkCalls(workspaceId) });
}

/** After the files were read anew, the uses are shown anew, also in the warning before a commit. */
const usesAgain = (qc: QueryClient, workspaceId: string) => Promise.all([qc.invalidateQueries({ queryKey: qk.linkCalls(workspaceId) }), qc.invalidateQueries({ queryKey: ["link-breaks"] })]);

/** Looks again at what stands behind the links of a project. */
export function useLookAtLinks(workspaceId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (projectId: string) => commands.linkLook(projectId),
    onSettled: () => usesAgain(qc, workspaceId),
  });
}

/** Links that were looked at for the first time since the app began, with the projects that they had then. */
const looked = new Set<string>();

/**
 * Looks once at every link that nobody looked at yet. Only what was there at an earlier look can be said to be gone, so
 * the first look must not wait until something is changed.
 */
export function useFirstLook(workspaceId: string) {
  const qc = useQueryClient();
  const links = useLinks(workspaceId).data;
  const calls = useLinkCalls(workspaceId).data;
  useEffect(() => {
    if (!links || !calls) return;
    const fresh = links.filter((l) => !calls.some((c) => c.link_id === l.id)).map((l) => ({ project: l.from_id, key: `${l.id} ${l.from_id} ${l.to_id} ${l.kind}` })).filter(({ key }) => !looked.has(key));
    if (fresh.length === 0) return;
    for (const { key } of fresh) looked.add(key);
    void (async () => {
      // One after the other: it reads files, and nobody waits for it. What cannot be read is said on the page Links.
      for (const project of new Set(fresh.map((f) => f.project))) await commands.linkLook(project).catch(() => undefined);
      await qc.invalidateQueries({ queryKey: qk.linkCalls(workspaceId) });
    })();
  }, [links, calls, qc, workspaceId]);
}

/** What does not fit any more between a project and the ones it is linked with, as its files are now. `stamp` says which files. */
export function useBreaks(project: Project, stamp: string) {
  const qc = useQueryClient();
  return useQuery({
    queryKey: qk.linkBreaks(project.id, stamp),
    queryFn: async () => {
      const looked = await commands.linkLook(project.id);
      void qc.invalidateQueries({ queryKey: qk.linkCalls(project.workspace_id) });
      return looked.flatMap(({ link_id, calls }) => calls.filter((c) => c.state === "missing").map((call) => ({ link_id, call })));
    },
    // The other project can change too, and `stamp` knows nothing of it.
    staleTime: 0,
    refetchOnWindowFocus: true,
    retry: false,
    placeholderData: (before) => before,
  });
}

/** Adds a link. */
export function useAddLink() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (draft: LinkDraft) => commands.linkCreate(draft),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.links }),
  });
}

/**
 * Changes a part of a link. The command takes the whole link, so the rest is read again right before: what the screen
 * shows can be older than the last save. The form says why it failed, as long as it is there.
 */
export function useChangeLink(workspaceId: string, link: ProjectLink) {
  const qc = useQueryClient();
  const isHere = useIsHere();
  return useMutation({
    // One after the other, so that nothing is saved between the reading and the saving.
    scope: { id: `links-${workspaceId}` },
    mutationFn: async (change: Partial<LinkDraft>) => {
      const now = (await commands.linkList(workspaceId)).find((l) => l.id === link.id) ?? link;
      const { from_id, to_id, kind, title, note } = { ...now, ...change };
      // The tasks of a project that is not part of it any more do not touch it.
      const own = now.tasks.filter((t) => t.project_id === from_id || t.project_id === to_id).map((t) => t.id);
      return commands.linkUpdate(link.id, { from_id, to_id, kind, title, note, task_ids: change.task_ids ?? own });
    },
    onError: (e) => {
      if (!isHere.current) toast.error(`The link about ${link.title} was not saved. ${errorMessage(e)}`);
    },
    onSettled: async (_saved, error, { note }) => {
      await qc.invalidateQueries({ queryKey: qk.links });
      const { notes, write } = useLinkNotes.getState();
      // What was typed while it was saved stays.
      if (!error && note !== undefined && notes[link.id] === note) write(link.id, undefined);
    },
  });
}

/** Deletes a link. */
export function useDeleteLink() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (link: ProjectLink) => commands.linkDelete(link.id),
    onSuccess: (_, link) => useLinkNotes.getState().write(link.id, undefined),
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.links }),
  });
}

/** Keeps or dismisses a link that was found. The answer is the new link, when it is kept. */
export function useDecideFound() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ found, keep }: { found: FoundLink; keep: boolean }) => {
      if (keep) return commands.linkKeep(found.id);
      await commands.linkDismiss(found.id);
      return null;
    },
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.links }),
  });
}

/** Looks through the files of all projects for links. It goes on when the user leaves the screen. */
export function useDetectLinks(workspaceId: string) {
  const qc = useQueryClient();
  const isHere = useIsHere();
  return useMutation({
    mutationKey: qk.linkDetecting(workspaceId),
    mutationFn: () => commands.linkDetect(workspaceId),
    onSuccess: async ({ found }) => {
      await qc.cancelQueries({ queryKey: qk.linkFound(workspaceId) });
      qc.setQueryData(qk.linkFound(workspaceId), found);
      if (!isHere.current && found.length > 0) toast(`${plural(found.length, "link")} found between your projects. Look at them on Links.`);
    },
    onSettled: () => usesAgain(qc, workspaceId),
    onError: (e) => {
      if (!isHere.current) toast.error(`The projects could not be looked through. ${errorMessage(e)}`);
    },
  });
}

/** Whether the projects are looked through now, also when that began before this screen was opened. */
export const useIsDetecting = (workspaceId: string): boolean => useIsMutating({ mutationKey: qk.linkDetecting(workspaceId) }) > 0;

/** Opens a web page in the user's browser. */
export async function openLink(url: string): Promise<void> {
  try {
    await commands.linkOpen(url);
  } catch (e) {
    toast.error("The page was not opened", { description: errorMessage(e) });
  }
}
