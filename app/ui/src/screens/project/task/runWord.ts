import type { Run, RunKind } from "@/bindings";

const words: Partial<Record<RunKind, string>> = { execute: "Work", verify: "Review", summarize: "File overview" };

/** What a run was for. */
export const runWord = ({ kind }: Pick<Run, "kind">) => words[kind] ?? "Run";
