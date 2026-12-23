import type { Run, RunKind } from "@/bindings";

const words: Record<RunKind, string> = {
  route: "Sizing",
  plan: "Planning",
  execute: "Work",
  verify: "Review",
  review: "Design review",
  summarize: "File overview",
  watch: "Focus check",
  research: "Research",
  propose: "Inbox",
};

/** What a run was for. */
export const runWord = ({ kind }: Pick<Run, "kind">) => words[kind];

/** The same for a word that comes from outside, or nothing when it is not a kind of run. */
export const runWordOf = (kind: string | null) => (kind && Object.hasOwn(words, kind) ? words[kind as RunKind] : null);
