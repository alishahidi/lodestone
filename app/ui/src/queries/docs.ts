import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/bindings";
import { qk } from "./keys";

/** Every document of a project. Editors and tasks change files too, so it is read again when the window is looked at. */
export function useDocs(projectId: string) {
  return useQuery({ queryKey: qk.docs(projectId), queryFn: () => commands.docList(projectId), refetchOnWindowFocus: true, staleTime: 0 });
}

/** The documents of several projects, in the order of the ids. */
export function useDocsOf(projectIds: string[]) {
  return useQueries({ queries: projectIds.map((id) => ({ queryKey: qk.docs(id), queryFn: () => commands.docList(id) })) });
}

export function useDoc(projectId: string, path: string | null) {
  return useQuery({ queryKey: qk.doc(projectId, path ?? ""), queryFn: () => commands.docRead(projectId, path ?? ""), enabled: path !== null, refetchOnWindowFocus: true, staleTime: 0 });
}

/** Saves a document. Without a stamp it is a new one. */
export function useSaveDoc(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { path: string; text: string; stamp: string | null }) => commands.docSave(projectId, v.path, v.text, v.stamp),
    onSuccess: (doc) => {
      qc.setQueryData(qk.doc(projectId, doc.path), doc);
      return qc.invalidateQueries({ queryKey: qk.docs(projectId), exact: true });
    },
    // It was refused because the file is newer: then the user sees that one, and decides.
    onError: (_, { path }) => qc.invalidateQueries({ queryKey: qk.doc(projectId, path) }),
  });
}

/** Writes a copy into the folder for downloads. The answer is where it is. */
export function useExportDoc() {
  return useMutation({ mutationFn: (v: { name: string; text: string }) => commands.docExport(v.name, v.text) });
}
