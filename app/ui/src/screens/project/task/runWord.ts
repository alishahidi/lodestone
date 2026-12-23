import type { Run, RunExitStatus, RunKind } from "@/bindings";
import type { Status } from "@/components/Status";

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

/** How a run ended, after the word for what it was for. */
export const ends: Record<RunExitStatus, { status: Status; word: string }> = {
  running: { status: "in_progress", word: "is going on" },
  success: { status: "done", word: "ended" },
  failed: { status: "failed", word: "failed" },
  cancelled: { status: "skipped", word: "was stopped" },
  paused: { status: "paused", word: "paused" },
  interrupted: { status: "failed", word: "ended with Lodestone" },
  loop_detected: { status: "failed", word: "went in circles" },
  budget_stopped: { status: "failed", word: "reached the budget" },
  drifted: { status: "failed", word: "left its task" },
  max_turns: { status: "failed", word: "took too many turns" },
};
