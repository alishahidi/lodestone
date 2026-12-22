import type { Run } from "@/bindings";

/** What a run was for. */
export const runWord = ({ kind }: Pick<Run, "kind">) => (kind === "execute" ? "Work" : "Review");
