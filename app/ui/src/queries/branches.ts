import { keepPreviousData, useMutation, useQueries, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { commands, type Finish, type GitWords } from "@/bindings";
import { useBranches } from "@/stores/branches";
import { refreshWork } from "./hooks";
import { qk } from "./keys";

/** The value once it has not changed for a moment, so that not each key asks git. */
function useCalm(value: string): string {
  const [calm, setCalm] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setCalm(value), 250);
    return () => clearTimeout(timer);
  }, [value]);
  return calm;
}

/** Which branch a request would get, and which others are there. */
export function useBranchIdea(projectId: string, request: string) {
  const calm = useCalm(request);
  return useQuery({
    queryKey: qk.branchIdea(projectId, calm),
    queryFn: () => commands.branchSuggest(projectId, calm),
    placeholderData: keepPreviousData,
    refetchOnWindowFocus: true,
  });
}

/** The same for several projects at once, in their order. */
export function useBranchIdeas(projectIds: string[], request: string) {
  return useQueries({
    queries: projectIds.map((id) => ({ queryKey: qk.branchIdea(id, request), queryFn: () => commands.branchSuggest(id, request), refetchOnWindowFocus: true })),
  });
}

/** Lets Claude Code name the branch by the rules of the user. */
export function useNameBranch(projectId: string) {
  return useMutation({ mutationFn: (request: string) => commands.branchName(projectId, request) });
}

/** The branches of a project. The user can change them in a terminal at any time. */
export function useBranchList(projectId: string) {
  return useQuery({ queryKey: qk.branchList(projectId), queryFn: () => commands.branchList(projectId), refetchOnWindowFocus: true });
}

/** Reads again what a changed branch changes. */
function refresh(qc: QueryClient, projectId: string) {
  qc.invalidateQueries({ queryKey: qk.branches(projectId) });
  return refreshWork(qc, projectId);
}

export function useCreateBranch(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { name: string; base: string; finish: Finish }) => commands.branchCreate(projectId, v.name, v.base, v.finish),
    onSettled: () => refresh(qc, projectId),
  });
}

export function useRenameBranch(projectId: string) {
  const qc = useQueryClient();
  return useMutation({ mutationFn: (v: { name: string; to: string }) => commands.branchRename(projectId, v.name, v.to), onSettled: () => refresh(qc, projectId) });
}

/** Asks the remote what is new. */
export function useNews(projectId: string) {
  const qc = useQueryClient();
  return useMutation({ mutationFn: () => commands.branchNews(projectId), onSettled: () => refresh(qc, projectId) });
}

/** Switches the folders of these projects to a branch, with what is not committed. */
export function useMoveBranch() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { projectIds: string[]; name: string }) => commands.branchMove(v.projectIds, v.name),
    onSettled: (_data, _error, v) => Promise.all(v.projectIds.map((id) => refresh(qc, id))),
  });
}

export function useDeleteBranch(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => commands.branchDelete(projectId, name),
    onSuccess: (_, name) => {
      // It cannot take the next work any more.
      if (useBranches.getState().chosen[projectId]?.name === name) useBranches.getState().choose(projectId, undefined);
    },
    onSettled: () => refresh(qc, projectId),
  });
}

/** What a pull request would say, from the commits, without tokens. */
export function usePullDraft(projectId: string, name: string, into: string) {
  return useQuery({ queryKey: qk.pullDraft(projectId, name, into), queryFn: () => commands.branchPullDraft(projectId, name, into), staleTime: 0 });
}

/** Lets Claude Code write the words of a pull request. */
export function usePullWords(projectId: string) {
  return useMutation({ mutationFn: (v: { name: string; into: string }) => commands.branchPullWords(projectId, v.name, v.into) });
}

/** Pushes the branch, and makes its pull request when it has none. */
export function usePull(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { name: string; into: string } & GitWords) => commands.branchPull(projectId, v.name, v.into, v.title, v.text),
    onSettled: () => refresh(qc, projectId),
  });
}

export function useCheckPull(projectId: string) {
  const qc = useQueryClient();
  return useMutation({ mutationFn: (name: string) => commands.branchPullCheck(projectId, name), onSettled: () => refresh(qc, projectId) });
}
