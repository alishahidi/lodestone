import type { WalkView } from "@/bindings";

const kinds = ["branches", "conflict", "change", "document", "plan"] as const;

/** What stands beside a talk, and to which of its messages it belongs. */
export interface Shown {
  kind: (typeof kinds)[number];
  walkId: string;
}

/** In the address it is one word, so that it is there again after a reload. */
export const wordOf = ({ kind, walkId }: Shown) => `${kind}.${walkId}`;

export function shownOf(word: string | null): Shown | null {
  const [kind, walkId] = (word ?? "").split(".");
  const known = kinds.find((k) => k === kind);
  return known && walkId ? { kind: known, walkId } : null;
}

/** What fits best beside a talk, by the newest message that has something to show. */
export function fitsBeside(views: WalkView[]): Shown | null {
  for (const { walk } of views.toReversed()) {
    const has = (kind: string, ...states: string[]) => walk.steps.some((s) => s.kind === kind && states.includes(s.state));
    if (has("plan", "needs_you", "done")) return { kind: "plan", walkId: walk.id };
    if (has("document", "done")) return { kind: "document", walkId: walk.id };
    if (walk.steps.some((s) => s.kind === "change" && s.task_id)) return { kind: "change", walkId: walk.id };
    if (walk.merge && !has("prepare", "waiting")) return { kind: "branches", walkId: walk.id };
  }
  return null;
}
