/** What the browser's stand-in understands of a request: it looks for a few words. */
import type { Asked, AskedStep, Understood, WorkKind } from "@/bindings";

/** The words that ask for each step of git, and how the step is told. */
const gitWords: [AskedStep, WorkKind, RegExp, string][] = [
  ["get", "pull", /\b(pull|update the branch)\b(?! request)/i, "Get the newest commits"],
  ["commit", "commit", /\bcommit\b/i, "Commit what is in your folder"],
  ["push", "commit", /\bpush\b/i, "Push the branch"],
  ["merge", "merge", /\bmerge\b/i, "Merge the branch"],
  ["pull_request", "pull_request", /\b(pull request|pr)\b/i, "Ask others to take it in"],
];

const words: [WorkKind, RegExp][] = [
  ["review", /\breview\b/i],
  ["investigate", /\bwhy\b|\bfind out\b/i],
  ["report", /\breport\b|\bonly tell\b|\bexplain\b/i],
];

export function understand(request: string, correction: string, branches: string[]): Understood {
  const said = correction || request;
  const git = gitWords.flatMap(([step, kind, sign, text]) => {
    const quote = sign.exec(said)?.[0];
    const branch = step === "commit" || step === "push" ? null : (branches.find((b) => said.includes(` ${b}`)) ?? null);
    return quote ? [{ kind, asked: { step, words: text, quote, branch } satisfies Asked }] : [];
  });
  const only = words.find(([, sign]) => sign.test(said));
  const place = /\bnew branch\b/i.test(said) ? "new" : "current";
  const first = said.trim().split("\n")[0] ?? "";
  if (/^(make it better|fix it)\W*$/i.test(request.trim()) && !correction) {
    return { kind: "fix", steps: [], place, branch: null, gives: "Something works better.", question: "What should be different?" };
  }
  const isGitOnly = git.length > 0 && /^(please |only |just )*(pull|commit|push|merge|open|create|update the branch)\b/i.test(said);
  if (isGitOnly) return { kind: git[0]!.kind, steps: git.map((g) => g.asked), place, branch: null, gives: "The branch is where you want it.", question: null };
  const work: Asked = { step: only ? "answer" : "change", words: first, quote: first, branch: null };
  return {
    kind: only?.[0] ?? (/\bfix\b/i.test(said) ? "fix" : "feature"),
    steps: [work, ...git.map((g) => g.asked)],
    place, branch: null, gives: only ? "An answer. No file is changed." : "The change is in your folder.", question: null,
  };
}
