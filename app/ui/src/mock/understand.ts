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

/** "Merge staging into this, tell me what changed, and test it": one branch comes into another one, with what goes with it. */
function gets(said: string, branches: string[]): Understood | null {
  const quote = /\bmerge (\S+) into (this branch|this|\S+)/i.exec(said);
  const from = branches.find((b) => b === quote?.[1]);
  if (!quote || !from) return null;
  const into = branches.find((b) => quote[2] === b) ?? null;
  const more: [AskedStep, RegExp, string][] = [
    ["answer", /\b(tell me|what (this )?changed|safe|explain)\b/i, "Say what changes and what can go wrong"],
    ["test", /\b(test|works?)\b/i, "Run the tests"],
    ["push", /\bpush\b/i, "Push the branch"],
  ];
  const others = more.flatMap(([step, sign, words]): Asked[] => {
    const found = sign.exec(said)?.[0];
    return found ? [{ step, words, quote: found, branch: null }] : [];
  });
  const first: Asked = { step: "get", words: `Bring ${from} into ${into ?? "this branch"}`, quote: quote[0], branch: from };
  return { kind: "pull", steps: [first, ...others], place: into ? "named" : "current", branch: into, gives: "The merge is looked at, tested, and then in your branch.", question: null };
}

const words: [WorkKind, RegExp][] = [
  ["review", /\breview\b/i],
  ["investigate", /\bwhy\b|\bfind out\b/i],
  ["report", /\breport\b|\bonly tell\b|\bexplain\b/i],
];

/** A document that is asked for beside the rest. */
const documentSign = /\b(?:create|write|make) (?:me )?(?:a |the )?doc(?:ument)?\b/i;

export function understand(request: string, correction: string, branches: string[], projects: { name: string; why: string }[] = []): Understood {
  const answer = read(request, correction, branches);
  const said = correction || request;
  const hasMerge = answer.steps.some((s) => s.step === "get" || s.step === "merge");
  const quote = documentSign.exec(said)?.[0];
  const isOnlyDocument = quote !== undefined && new RegExp(`^(please )?${documentSign.source}`, "i").test(said.trim());
  return {
    ...answer,
    ...(isOnlyDocument ? { steps: [], kind: "report" as const, gives: "A document that you can read and share." } : {}),
    document: quote ? { title: hasMerge ? "What comes with this" : "What was found", quote } : null,
    projects: hasMerge ? projects.map(({ name, why }) => ({ name, why, changes: new RegExp(`\\balso in ${name}\\b`, "i").test(said) })) : [],
    uses: [],
    brief: hasMerge ? { done_when: ["The tests passed on the merged files."], not_in_it: [], assumed: [`It is merged into the branch you are on.`] } : { done_when: [], not_in_it: [], assumed: [] },
  };
}

function read(request: string, correction: string, branches: string[]): Understood {
  const said = correction || request;
  const merge = gets(said, branches);
  if (merge) return merge;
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
  // "Explain it, then fix it": an answer with a change after it.
  const quote = only && /\bthen fix it\b/i.exec(said)?.[0];
  const then: Asked[] = quote ? [{ step: "change", words: "Fix it", quote, branch: null }] : [];
  return {
    kind: only?.[0] ?? (/\bfix\b/i.test(said) ? "fix" : "feature"),
    steps: [work, ...then, ...git.map((g) => g.asked)],
    place, branch: null, gives: only && !quote ? "An answer. No file is changed." : "The change is in your folder.", question: null,
  };
}
