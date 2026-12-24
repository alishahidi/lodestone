import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type AttachedTo } from "@/bindings";
import { placeKey } from "@/stores/attach";
import { qk } from "./keys";

/** What is attached to a request that is no task yet. */
export function useAttached(to: AttachedTo) {
  return useQuery({ queryKey: qk.attached(placeKey(to)), queryFn: () => commands.attachList(to), staleTime: 0 });
}

/** Files by their paths, or a pasted picture. */
export type NewFiles = { paths: string[] } | { picture: Blob };

/** The bytes of a picture as Base64, which is the shortest way through the bridge. */
async function asBase64(picture: Blob): Promise<string> {
  const bytes = new Uint8Array(await picture.arrayBuffer());
  let text = "";
  // In pieces, because a call takes only so many arguments.
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
}

/** Attaches files or a picture to a request. */
export function useAttach(to: AttachedTo) {
  const qc = useQueryClient();
  return useMutation({
    scope: { id: `attach-${placeKey(to)}` },
    mutationFn: async (files: NewFiles) =>
      "paths" in files ? commands.attachFiles(to, files.paths) : commands.attachPicture(to, await asBase64(files.picture)),
    onSuccess: ({ files }) => qc.setQueryData(qk.attached(placeKey(to)), files),
  });
}

/** Takes a file away again. */
export function useDetach(to: AttachedTo) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => commands.attachRemove(id),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.attached(placeKey(to)) }),
  });
}

/** Most files that are offered after an `@`. */
const MAX_OFFERED = 12;

/** The files of these projects that fit what stands after an `@`, the best of each project first. */
export function useFilesLike(projectIds: string[], words: string | null) {
  return useQueries({
    queries: projectIds.map((id) => ({
      queryKey: qk.filesLike(id, words ?? ""),
      queryFn: () => commands.projectFilesLike(id, words ?? ""),
      enabled: words !== null,
      placeholderData: (before: string[] | undefined) => before,
    })),
    combine: (all) => {
      const most = Math.max(1, Math.floor(MAX_OFFERED / Math.max(1, all.length)));
      // One project alone shows all that was found.
      return all.flatMap((one, i) => (one.data ?? []).slice(0, all.length > 1 ? most : undefined).map((path) => ({ project: projectIds[i] ?? "", path })));
    },
  });
}
