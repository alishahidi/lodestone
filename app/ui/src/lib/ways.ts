import type { TaskWay } from "@/bindings";

/** The ways in which a request can be done, the one with the least around it first. */
export type Way = "quick" | "normal" | "plan";

/** What each button says, and what comes of it. A plan has another word where one is begun already. */
export const ways: Record<Way, { button: string; what: string }> = {
  quick: { button: "Do it now", what: "One session at once. No plan and no review." },
  normal: { button: "As one task", what: "One task with your checks and a review." },
  plan: { button: "Plan it", what: "Lodestone first says how big it is. You approve the tasks." },
};

/** Something large is made or turned over. One word such as "dashboard" says nothing: it can be the title where a letter is wrong. */
const large = /\b(from scratch|redesign|rewrite|migrate|integrate)\b|\b(build|implement|create|make|write|develop|design|introduce|set up|add)\b.{0,30}\b(module|system|architecture|integration|dashboard|authentication|support for|(new|whole) (app|service|project))\b(?!\s+(tests?|titles?|names?|page|button|time|text|faster|smaller|shorter))/i;
/** It begins with the word for a small thing. */
const small = /^\W*(please\s+)?(fix|correct|rename|move|remove|delete|explain|find|show|why|what|where|how)\b/i;

/** The way that fits a request by its look. It costs nothing, and the user decides. */
export function suggestWay(request: string): Way {
  const text = request.trim();
  const points = text.split("\n").filter((l) => /^\s*([-*]|\d+[.)])\s/.test(l)).length;
  if ((large.test(text) && !small.test(text)) || text.length > 700 || points > 5) return "plan";
  return text.length <= 160 && points <= 1 ? "quick" : "normal";
}

/** What the backend calls it. */
export const taskWay = (way: Exclude<Way, "plan">, withChecks: boolean): TaskWay => (way === "quick" && withChecks ? "quick_checked" : way);
