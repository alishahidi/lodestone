import { useEffect, useRef } from "react";
import { useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { commands, type FoundLink, type LinkDraft, type ProjectLink } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { qk } from "./keys";

/** Every link of a workspace, oldest first, with the status of the tasks that touch it. */
export function useLinks(workspaceId: string) {
  return useQuery({ queryKey: qk.linkList(workspaceId), queryFn: () => commands.linkList(workspaceId) });
}

/** The links that were found in the files and wait for the user. */
export function useFoundLinks(workspaceId: string) {
  return useQuery({ queryKey: qk.linkFound(workspaceId), queryFn: () => commands.linkFound(workspaceId) });
}

/** What a link says, to change a part of it. */
export const draftOf = ({ from_id, to_id, kind, title, note, tasks }: ProjectLink): LinkDraft => ({
  from_id, to_id, kind, title, note, task_ids: tasks.map((t) => t.id),
});

/** Adds a link, or changes the one with this id. */
export function useSaveLink(workspaceId: string) {
  const qc = useQueryClient();
  return useMutation({
    // One after the other: each change sends the whole link.
    scope: { id: `links-${workspaceId}` },
    mutationFn: ({ id, draft }: { id: string | null; draft: LinkDraft }) => (id ? commands.linkUpdate(id, draft) : commands.linkCreate(draft)),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.links }),
  });
}

/** Deletes a link. */
export function useDeleteLink() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (link: ProjectLink) => commands.linkDelete(link.id),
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
  const isHere = useRef(true);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
    };
  }, []);
  return useMutation({
    mutationKey: qk.linkDetecting(workspaceId),
    mutationFn: () => commands.linkDetect(workspaceId),
    onSuccess: async ({ found }) => {
      await qc.cancelQueries({ queryKey: qk.linkFound(workspaceId) });
      qc.setQueryData(qk.linkFound(workspaceId), found);
      if (!isHere.current && found.length > 0) toast(`${plural(found.length, "link")} found between your projects. Look at them on Links.`);
    },
    onError: (e) => {
      if (!isHere.current) toast.error(`The projects could not be looked through. ${errorMessage(e)}`);
    },
  });
}

/** Whether the projects are looked through now, also when that began before this screen was opened. */
export const useIsDetecting = (workspaceId: string): boolean => useIsMutating({ mutationKey: qk.linkDetecting(workspaceId) }) > 0;
