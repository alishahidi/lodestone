import { useMutation } from "@tanstack/react-query";
import { commands, type Related, type Understood } from "@/bindings";
import { aboutText, withPicked, type Said } from "@/lib/request";
import { useBox, type About } from "@/stores/box";
import { useBranches } from "@/stores/branches";
import { listenForProgress, usePlanning } from "@/stores/planning";
import { useUnderstood } from "@/stores/understood";
import { qk } from "./keys";

/** Fills in the branch that a request asks for. The user can still change it. */
async function chooseBranch(projectId: string, request: string, { place, branch, steps }: Understood, before: Understood | null) {
  // A merge alone names its branch itself, unless it wants a new one.
  if (!steps.some((s) => s.step === "change" || (s.step === "get" && place === "new"))) return;
  const { choose } = useBranches.getState();
  // A new branch that the user chose already keeps its name.
  if (place === "new" && useBranches.getState().chosen[projectId]?.is_new) return;
  if (place === "current") {
    // What the user chose by hand stays, but not what the answer before chose.
    if (before && before.place !== "current") choose(projectId, undefined);
    return;
  }
  const { new: idea } = await commands.branchSuggest(projectId, request);
  choose(projectId, place === "named" && branch ? { ...idea, name: branch, base: branch, is_new: false } : idea);
}

/** What the user said until now about the answers to a request. */
function saidOf(projectId: string, request: string): Said[] {
  const known = useUnderstood.getState().known[projectId];
  return known?.request === request ? known.said : [];
}

/** Lets Claude Code say what a request asks for. Nothing starts. `correction` is about `before`, the answer until now. */
export function useUnderstand(projectId: string) {
  return useMutation({
    mutationKey: qk.understanding(projectId),
    onMutate: () => usePlanning.getState().startRun(projectId),
    mutationFn: async (v: { request: string; correction: string; before: Understood | null; related?: Related; about?: About }) => {
      const { about, picked } = useBox.getState();
      const said = v.before ? [...saidOf(projectId, v.request), { question: v.before.question ?? null, words: v.correction }] : [];
      // Without it the request is still read, only without a word about how it goes.
      await listenForProgress().catch(() => undefined);
      // An earlier correction still counts, so each is told again.
      const told = aboutText(v.about ?? about[projectId], picked[projectId], useBranches.getState().chosen[projectId]);
      const heard = await commands.requestUnderstand(projectId, v.request, said.map((s) => s.words).join("\n"), v.before, told);
      const answer = withPicked(heard, picked[projectId], v.related);
      await chooseBranch(projectId, v.request, answer, v.before);
      return { answer, said };
    },
    onSuccess: ({ answer, said }, { request }) => useUnderstood.getState().keep(projectId, { request, answer, said }),
  });
}

/** Stops the reading of a request. What was typed stays. */
export function useStopReadingRequest(projectId: string) {
  return useMutation({ mutationFn: () => commands.requestStopReading(projectId) });
}
