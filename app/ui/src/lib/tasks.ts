import type { Task } from "@/bindings";

/** Somebody works on it, or checks it. */
export const isActive = ({ status }: Task) => status === "in_progress" || status === "verifying";

/** Nothing is left to do for it. */
export const isOver = ({ status }: Task) => status === "done" || status === "skipped";

/** It goes on only when the user tries it again. */
export const needsPerson = ({ status }: Task) =>
  status === "needs_human" || status === "failed" || status === "blocked";
