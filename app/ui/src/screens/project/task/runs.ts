import type { Run } from "@/bindings";

/** The newest run that did the task, not one that reviewed it. */
export const lastWork = (runs: Run[]) => runs.findLast((r) => r.kind === "execute");
