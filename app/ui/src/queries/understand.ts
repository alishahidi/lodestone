import { useMutation } from "@tanstack/react-query";
import { commands, type Understood } from "@/bindings";
import { useBranches } from "@/stores/branches";
import { useUnderstood } from "@/stores/understood";

/** Fills in the branch that a request asks for. The user can still change it. */
async function chooseBranch(projectId: string, request: string, { place, branch, steps }: Understood, isCorrected: boolean) {
  if (!steps.some((s) => s.step === "change")) return;
  const { choose } = useBranches.getState();
  if (place === "current") {
    // What the user chose by hand stays, but not what the answer before chose.
    if (isCorrected) choose(projectId, undefined);
    return;
  }
  const { new: idea } = await commands.branchSuggest(projectId, request);
  choose(projectId, place === "named" && branch ? { ...idea, name: branch, base: branch, is_new: false } : idea);
}

/** Lets Claude Code say what a request asks for. Nothing starts. `correction` is about `before`, the answer until now. */
export function useUnderstand(projectId: string) {
  return useMutation({
    mutationFn: async (v: { request: string; correction: string; before: Understood | null }) => {
      const answer = await commands.requestUnderstand(projectId, v.request, v.correction, v.before);
      await chooseBranch(projectId, v.request, answer, v.before !== null);
      return answer;
    },
    onSuccess: (answer, { request }) => useUnderstood.getState().keep(projectId, { request, answer }),
  });
}
