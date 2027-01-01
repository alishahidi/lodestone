import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router";
import { toast } from "sonner";
import { commands, type Decision, type MergeDraft } from "@/bindings";
import { markPage } from "@/lib/markPage";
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
  useGitChange(projectId, (v: { paths: string[]; message: string; stamp: string; knownSecrets: string[] }) => commands.gitCommit(projectId, v.paths, v.message, v.stamp, v.knownSecrets));

export const useUndoCommit = (projectId: string) => useGitChange(projectId, (commit: string) => commands.gitUndoCommit(projectId, commit));

export const usePush = (projectId: string) => useGitChange(projectId, (name: string) => commands.gitPush(projectId, name));

export const useTarget = (projectId: string) =>
  useGitChange(projectId, (v: { name: string; target: string }) => commands.gitTarget(projectId, v.name, v.target));

/** Lets Claude Code write the message of a commit. */
export const useCommitWords = (projectId: string) => useMutation({ mutationFn: (paths: string[]) => commands.gitCommitWords(projectId, paths) });

/** The merge that waits for the user's decisions, or `null`. */
export function useMergeDraft(projectId: string) {
  return useQuery({ queryKey: qk.mergeDraft(projectId), queryFn: () => commands.mergeDraft(projectId) });
}

/** A merge that the user clicked. When it does not fit, it leads to the places to decide. Who went elsewhere is only told. */
function useMerging<V>(projectId: string, merge: (v: V) => Promise<MergeDraft | null>) {
  const qc = useQueryClient();
  const navigate = useNavigate();
  return useGitChange(projectId, async (v: V) => {
    const isStill = markPage();
    const draft = await merge(v);
    qc.setQueryData(qk.mergeDraft(projectId), draft);
    const decide = () => void navigate(`/p/${projectId}/code`);
    if (draft && isStill()) decide();
    else if (draft) toast.warning("A merge waits for you. Both branches changed the same lines.", { action: { label: "Decide", onClick: decide } });
    return draft;
  });
}

export const useMergeBranch = (projectId: string) =>
  useMerging(projectId, (v: { name: string; into: string }) => commands.branchMerge(projectId, v.name, v.into));

/** Brings the newest commits of the remote, or of another branch, into the branch that is checked out. */
export const useGet = (projectId: string) => useMerging(projectId, (from: string | null) => commands.gitGet(projectId, from, null, false));

/** The code of an error for which the remote is the reason. Then a merge can take what is on this computer. */
export const besideRemote = "beside_remote";

/** Merges any branch into any other one, each as new as it is, or only as new as this computer has it. */
export const useMergeAny = (projectId: string) =>
  useMerging(projectId, (v: { from: string; into: string; onlyHere: boolean }) => commands.gitGet(projectId, v.from, v.into, v.onlyHere));

export const useUndoMerge = (projectId: string) => useGitChange(projectId, (v: { commit: string; name?: string }) => commands.gitUndoMerge(projectId, v.commit, v.name ?? null));

const samePlace = (a: Decision, b: Decision) => a.path === b.path && a.number === b.number;

/** Keeps a decision about one place. Two that follow each other quickly are kept in their order. */
export function useDecide(projectId: string) {
  const qc = useQueryClient();
  const key = qk.mergeDraft(projectId);
  return useMutation({
    scope: { id: `merge ${projectId}` },
    onMutate: (made: Decision) => {
      // An answer from before must not come over it.
      void qc.cancelQueries({ queryKey: key });
      qc.setQueryData<MergeDraft | null>(key, (d) => d && { ...d, decisions: [...d.decisions.filter((one) => !samePlace(one, made)), made] });
    },
    // All of them, so the next one also brings what could not be kept before.
    mutationFn: () => commands.mergeDecide(projectId, qc.getQueryData<MergeDraft | null>(key)?.decisions ?? []),
  });
}

/** Lets Claude Code say what both sides wanted. */
export function useExplainMerge(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => commands.mergeExplain(projectId),
    // Only its words: something may have been decided meanwhile.
    onSuccess: ({ explained }) => void qc.setQueryData<MergeDraft | null>(qk.mergeDraft(projectId), (d) => d && { ...d, explained }),
  });
}

/** Runs the project's own commands on the merge as it is decided. */
export const useTryMerge = (projectId: string) => useMutation({ mutationFn: () => commands.mergeCheck(projectId) });

export const useFinishMerge = (projectId: string) => useGitChange(projectId, () => commands.mergeFinish(projectId));

export const useDropMerge = (projectId: string) => useGitChange(projectId, () => commands.mergeDrop(projectId));

/** What is known about how a project works with git, and where that is from. */
export function useGitFacts(projectId: string) {
  return useQuery({ queryKey: qk.gitFacts(projectId), queryFn: () => commands.gitFacts(projectId) });
}

/** The branches that the team shares, as far as they are known already. A list of branches does not wait for them. */
export const useShared = (projectId: string) => useGitFacts(projectId).data?.shared.map((s) => s.value) ?? [];

/** Lets Claude Code look for rules in the files of a project. */
export const useFindRules = (projectId: string) => useMutation({ mutationFn: () => commands.gitRules(projectId) });
