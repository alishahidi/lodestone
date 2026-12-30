import { useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type CodePart, type Written } from "@/bindings";
import { linesIn } from "@/lib/patch";
import { newNoteId, useCode, type Ask } from "@/stores/code";
import { refreshWork } from "./hooks";
import { qk } from "./keys";

/** Every file of a project, read only when somebody wants to see them. */
export function useCodeFiles(projectId: string, isWanted: boolean) {
  return useQuery({ queryKey: qk.codeFiles(projectId), queryFn: () => commands.codeFiles(projectId), enabled: isWanted, refetchOnWindowFocus: true });
}

/** The whole text of a file as it is now. `version` changes when the file may have. */
export function useCodeText(projectId: string, path: string | null, version: string) {
  return useQuery({
    queryKey: qk.codeText(projectId, path ?? "", version),
    queryFn: () => commands.codeRead(projectId, path ?? ""),
    enabled: path !== null,
    retry: false,
    staleTime: 0,
    // The same file stays on the screen while it is read again.
    placeholderData: (before, query) => (query?.queryKey[3] === path ? before : undefined),
    refetchOnWindowFocus: true,
  });
}

/** Something that writes a file. Afterwards everything about the folder is read again, also when it failed. */
function useWriting<V extends { path: string }>(projectId: string, write: (v: V) => Promise<Written>, what: (v: V) => string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: write,
    onSuccess: (written, v) => useCode.getState().setDone(projectId, { path: v.path, what: what(v), written }),
    onSettled: () => {
      void refreshWork(qc, projectId);
      return qc.invalidateQueries({ queryKey: ["code", projectId] });
    },
  });
}

/** Saves a text into its file. `what` says afterwards what happened. */
export const useSaveCode = (projectId: string) =>
  useWriting(projectId, (v: { path: string; text: string; stamp: string; what: string }) => commands.codeSave(projectId, v.path, v.text, v.stamp), (v) => v.what);

export const useTakeOut = (projectId: string) =>
  useWriting(projectId, (v: { path: string; part: CodePart; stamp: string }) => commands.codeTakeOut(projectId, v.path, v.part, v.stamp), () => "This part is taken out.");

/** Undoes what was written last. */
export function usePutBack(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ path, written }: { path: string; written: Written }) => commands.codePutBack(projectId, path, written),
    onSuccess: () => useCode.getState().setDone(projectId, undefined),
    onSettled: () => {
      void refreshWork(qc, projectId);
      return qc.invalidateQueries({ queryKey: ["code", projectId] });
    },
  });
}

export const useOpenCode = (projectId: string) => useMutation({ mutationFn: ({ path, line }: { path: string; line: number | null }) => commands.codeOpen(projectId, path, line) });

/** Lets Claude Code write other lines. They are kept until the user takes them or not, also when they look at something else meanwhile. */
export function useChangeLines(projectId: string) {
  return useMutation({
    mutationKey: ["code-ask", projectId, "lines"],
    mutationFn: ({ ask, stamp }: { ask: Ask; stamp: string }) => commands.codeChange(projectId, ask.path, ask.from, ask.to, ask.words, stamp),
    onSuccess: ({ text, why }, { ask, stamp }) =>
      useCode.getState().change(projectId, (desk) => {
        const isSame = desk.ask?.path === ask.path && desk.ask.from === ask.from && desk.ask.to === ask.to;
        return isSame && desk.ask ? { ask: { ...desk.ask, answer: { text, why, stamp } } } : {};
      }),
  });
}

/** Lets Claude Code look at everything that is not committed. Its notes come to their lines, in the place of those from before. */
export function useReview(projectId: string) {
  return useMutation({
    mutationKey: ["code-ask", projectId, "review"],
    mutationFn: async () => {
      const said = await commands.codeReview(projectId);
      const paths = [...new Set(said.notes.map((n) => n.file))];
      // The line itself is kept with the note, so that it finds its place again.
      const texts = await Promise.all(paths.map((path) => commands.codeRead(projectId, path).then((t) => linesIn(t.text), () => [])));
      const lines = new Map(paths.map((path, i) => [path, texts[i] ?? []]));
      return { text: said.text, notes: said.notes.map((n) => ({ ...n, quote: lines.get(n.file)?.[n.line - 1] ?? "" })) };
    },
    onSuccess: ({ text, notes }) =>
      useCode.getState().change(projectId, (desk) => ({
        review: text,
        notes: [
          ...desk.notes.filter((n) => n.by !== "claude"),
          ...notes.map((n) => ({ id: newNoteId(), path: n.file, from: n.line, to: n.line, quote: n.quote, words: n.words, by: "claude" as const, isSerious: n.is_serious })),
        ],
      })),
  });
}

export const useStopCode = (projectId: string) => useMutation({ mutationFn: () => commands.codeStop(projectId) });

/** Whether Claude Code reads the code of this project now, also when the page was left and opened again. */
export const useIsReviewing = (projectId: string) => useIsMutating({ mutationKey: ["code-ask", projectId, "review"] }) > 0;
export const useIsChanging = (projectId: string) => useIsMutating({ mutationKey: ["code-ask", projectId, "lines"] }) > 0;

/** The newest commits of every branch. */
export function useHistory(projectId: string) {
  return useQuery({ queryKey: qk.gitHistory(projectId), queryFn: () => commands.gitHistory(projectId), refetchOnWindowFocus: true });
}
