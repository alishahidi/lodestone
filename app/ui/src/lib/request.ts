import type { Understood } from "@/bindings";

/** What the user said about an answer: to its question, or to correct it. */
export interface Said {
  question: string | null;
  words: string;
}

/**
 * The request as the work gets it. A session sees nothing of the talk before it, so all of it stands here: what the user agreed to,
 * their first words, and what they said after. Steps of git are left out, because the user clicks those.
 */
export function wholeRequest(request: string, answer: Understood | undefined, said: Said[]): string {
  if (said.length === 0) return request;
  const agreed = (answer?.steps ?? []).filter((s) => s.step === "change" || s.step === "answer").map((s) => s.words.trim());
  const talk = said.map(({ question, words }) => (question ? `The user was asked: ${question}\nThe user answered: ${words}` : `The user then said: ${words}`));
  const first = agreed.length > 0 ? [agreed.join("\n"), `The request, in the user's words:\n${request.trim()}`] : [request.trim()];
  return [...first, ...talk].join("\n\n");
}
