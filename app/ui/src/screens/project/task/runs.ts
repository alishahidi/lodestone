import type { Run } from "@/bindings";

/** Whether a run did what the task asks for, and does not judge or watch it. */
export const isWork = (run: Run) => run.kind === "execute" || run.kind === "research";

/** The newest run that did the task, not one that reviewed it. */
export const lastWork = (runs: Run[]) => runs.findLast(isWork);

/** The newest run, but not one that only looks at a session beside it. */
export const lastShown = (runs: Run[]) => runs.findLast((r) => r.kind !== "watch");

/** The tokens of a run. Those that were read from the cache are left out: they cost little, and would hide the rest. */
export const tokensOf = ({ usage }: Run) => usage.input_tokens + usage.output_tokens + usage.cache_write_tokens;
