import type { TaskWay } from "@/bindings";

/** The ways in which a request can be done, the one with the least around it first. */
export type Way = "quick" | "normal" | "plan";

export const ways: Record<Way, { name: string; what: string }> = {
  quick: { name: "Quick", what: "One session at once. No plan and no review." },
  normal: { name: "One task", what: "One task with your checks and a review." },
  plan: { name: "Plan", what: "Lodestone first says how big it is. You approve the tasks." },
};

/** Words that speak of more than one session can do. */
const large = /\b(module|system|architecture|redesign|rewrite|migrat\w*|integrat\w*|support for|dashboard|authentication|from scratch|new (app|service|project))\b/i;

/** The way that fits a request by its look. It costs nothing, and the user decides. */
export function suggestWay(request: string): Way {
  const text = request.trim();
  const points = text.split("\n").filter((l) => /^\s*([-*]|\d+[.)])\s/.test(l)).length;
  if (large.test(text) || text.length > 700 || points > 5) return "plan";
  return text.length <= 160 && points <= 1 ? "quick" : "normal";
}

/** What the backend calls it. */
export const taskWay = (way: Exclude<Way, "plan">, withChecks: boolean): TaskWay => (way === "quick" && withChecks ? "quick_checked" : way);
