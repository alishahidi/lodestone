import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type LibraryKind, type SourceKind, type SourceReview } from "@/bindings";
import { qk } from "./keys";

/** Where the items of a workspace came from. */
export function useLibrarySources(workspaceId: string) {
  return useQuery({ queryKey: qk.librarySources(workspaceId), queryFn: () => commands.librarySources(workspaceId) });
}

/** The rules in the folders above the projects of a workspace. */
export function useRulesAbove(workspaceId: string) {
  // Somebody can write them at any time.
  return useQuery({ queryKey: qk.rulesAbove(workspaceId), queryFn: () => commands.libraryRulesAbove(workspaceId), staleTime: 0 });
}

/** A place to read: a known one with its kind, or what somebody typed. */
export interface Place {
  /** The library to compare with. `null` for one that is still empty. */
  workspaceId: string | null;
  kind: SourceKind | null;
  address: string;
}

/** Reads a folder or a git address, and compares it with the library. Nothing is written. */
export function useLookAt() {
  return useMutation({ mutationFn: ({ workspaceId, kind, address }: Place) => commands.libraryLookAt(workspaceId, kind, address) });
}

/** Takes the items at these places of a review into the library. */
export function useTakeItems() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ workspaceId, review, chosen }: { workspaceId: string; review: SourceReview; chosen: number[] }) =>
      commands.libraryTake(review.id, workspaceId, review.stamp, chosen),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.library }),
  });
}

/** Makes a workspace whose library begins with these items: both or neither. */
export function useTakeIntoNew() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ name, review, chosen }: { name: string; review: SourceReview; chosen: number[] }) =>
      commands.libraryTakeIntoNew(review.id, name, review.stamp, chosen),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.workspaces }),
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

/** Looks through the items of these kinds for what must not leave this computer. */
export function usePackCheck(workspaceId: string, kinds: LibraryKind[]) {
  return useQuery({
    queryKey: qk.libraryPack(workspaceId, kinds),
    queryFn: () => commands.libraryPackCheck(workspaceId, kinds),
    enabled: kinds.length > 0,
    // The `.env` files of the projects can change at any time.
    staleTime: 0,
  });
}

/** What goes out, and where to. */
export interface PackTo {
  kinds: LibraryKind[];
  name: string;
  folder: string;
  /** Whether placeholders may stand where something private is. */
  placeholders: boolean;
  /** Whether a pack that is there already is written over. */
  replace: boolean;
}

/** Writes a pack, and gives its folder. */
export function useExportPack(workspaceId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ kinds, name, folder, placeholders, replace }: PackTo) =>
      commands.libraryPackExport(workspaceId, kinds, name, folder, placeholders, replace),
    // It looks again itself, and can find what was not there before. Then the screen must show it.
    onError: () => qc.invalidateQueries({ queryKey: qk.libraryPack(workspaceId, []) }),
  });
}
