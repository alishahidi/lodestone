import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/bindings";
import { refreshWork } from "./hooks";
import { qk } from "./keys";

/** The user changes files and commits outside this window too. */
const AGAIN_MS = 4000;

/** How the user's own folder stands: branch, target, what is not committed and not pushed. */
export function useGitNow(projectId: string) {
  return useQuery({
    queryKey: qk.gitNow(projectId),
    queryFn: () => commands.gitNow(projectId),
    refetchInterval: ({ state }) => (state.error ? false : AGAIN_MS),
    refetchOnWindowFocus: true,
  });
}

/** What is not committed, as a patch. */
export function useGitLook(projectId: string) {
  return useQuery({ queryKey: qk.gitLook(projectId), queryFn: () => commands.gitLook(projectId), staleTime: 0, refetchOnWindowFocus: true });
}

/** A change of git that the user clicked. Everything that git says is read again, also when it failed. */
function useGitChange<V, R>(projectId: string, change: (v: V) => Promise<R>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: change,
    onSettled: () => {
      void refreshWork(qc, projectId);
      return qc.invalidateQueries({ queryKey: qk.branches(projectId) });
    },
  });
}

export const useCommit = (projectId: string) =>
  useGitChange(projectId, (v: { paths: string[]; message: string; stamp: string }) => commands.gitCommit(projectId, v.paths, v.message, v.stamp));

export const useUndoCommit = (projectId: string) => useGitChange(projectId, (commit: string) => commands.gitUndoCommit(projectId, commit));

export const usePush = (projectId: string) => useGitChange(projectId, (name: string) => commands.gitPush(projectId, name));

export const useTarget = (projectId: string) =>
  useGitChange(projectId, (v: { name: string; target: string }) => commands.gitTarget(projectId, v.name, v.target));

/** Lets Claude Code write the message of a commit. */
export const useCommitWords = (projectId: string) => useMutation({ mutationFn: (paths: string[]) => commands.gitCommitWords(projectId, paths) });
