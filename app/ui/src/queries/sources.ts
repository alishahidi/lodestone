import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type SourceKind, type SourceReview } from "@/bindings";
import { qk } from "./keys";

/** Where the items of a workspace came from. */
export function useLibrarySources(workspaceId: string) {
  return useQuery({ queryKey: qk.librarySources(workspaceId), queryFn: () => commands.librarySources(workspaceId) });
}

/** A place to read: a known one with its kind, or what somebody typed. */
export interface Place {
  kind: SourceKind | null;
  address: string;
}

/** Reads a folder or a git address, and compares it with the library. Nothing is written. */
export function useLookAt(workspaceId: string) {
  return useMutation({ mutationFn: ({ kind, address }: Place) => commands.libraryLookAt(workspaceId, kind, address) });
}

/** Takes the items at these places of a review into the library. */
export function useTakeItems(workspaceId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ review, chosen }: { review: SourceReview; chosen: number[] }) =>
      commands.libraryTake(review.id, workspaceId, review.stamp, chosen),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.library }),
  });
}

/** Forgets a source with its items. Gives the names of those that stay. */
export function useRemoveSource() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => commands.libraryRemoveSource(id),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.library }),
  });
}
