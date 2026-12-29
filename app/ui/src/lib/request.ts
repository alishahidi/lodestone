import type { BranchChoice, Related, Understood } from "@/bindings";
import type { About } from "@/stores/box";

/** What the user said about an answer: to its question, or to correct it. */
export interface Said {
  question: string | null;
  words: string;
}

const OWN = "The request, in the user's words:\n";
/** The parts of a brief, with the headings that the work gets. */
const parts = [
  ["done_when", "Done when:"],
  ["not_in_it", "Not part of it:"],
  ["assumed", "Assumed, because the request does not say it:"],
] as const;
const ABOUT = "What it belongs to:";
const LIBRARY = "Use from the library:";

/**
 * The request as the work gets it: a good prompt of rough words. A session sees nothing of the talk before it, so all of it stands
 * here: what the user agreed to, their first words, what they said after, and how to tell that it is done. Steps of git are left out,
 * because the user clicks those.
 */
export function wholeRequest(request: string, answer: Understood | undefined, said: Said[], about?: About): string {
  const talk = said.map(({ question, words }) => (question ? `The user was asked: ${question}\nThe user answered: ${words}` : `The user then said: ${words}`));
  const brief = parts.flatMap(([part, title]) => {
    const points = answer?.brief?.[part] ?? [];
    // Words that the user changed as a whole can have this part already.
    return points.length > 0 && !request.includes(`\n${title}\n`) ? [`${title}\n${points.map((p) => `- ${p}`).join("\n")}`] : [];
  });
  const uses = answer?.uses?.length && !request.includes(`\n${LIBRARY}`) ? [`${LIBRARY} ${answer.uses.join(", ")}`] : [];
  const rest = [...talk, ...brief, ...uses, ...(about && !request.includes(`\n${ABOUT}\n`) ? [`${ABOUT}\n${about.text}`] : [])];
  if (rest.length === 0) return request;
  const agreed = said.length === 0 ? [] : (answer?.steps ?? []).filter((s) => s.step === "change" || s.step === "answer").map((s) => s.words.trim());
  const first = agreed.length > 0 ? [agreed.join("\n"), `${OWN}${request.trim()}`] : [request.trim()];
  return [...first, ...rest].join("\n\n");
}

/** The user's own words out of {@link wholeRequest}. */
export function ownWords(whole: string): string {
  const at = whole.indexOf(OWN);
  const from = at < 0 ? whole : whole.slice(at + OWN.length);
  const ends = ["The user was asked: ", "The user then said: ", ...parts.map(([, title]) => title), ABOUT, LIBRARY].map((sign) => from.indexOf(`\n\n${sign}`)).filter((end) => end > 0);
  return ends.length > 0 ? from.slice(0, Math.min(...ends)) : from;
}

/** What Claude Code is told beside the words: what the message belongs to, and which projects the user chose. */
export function aboutText(about: About | undefined, picked: Record<string, boolean> = {}, branch?: BranchChoice): string {
  const chosen = Object.entries(picked).map(([name, isOn]) => (isOn ? `The user wants the project ${name} to be read too.` : `The user does not want the project ${name} to be used.`));
  const what = branch?.is_new ? `a new branch for this request, ${branch.name}, which begins where ${branch.base} ends` : `the branch ${branch?.name} for this request`;
  const here = branch && `The user chose ${what}. "This branch", "my branch" and "here" mean ${branch.name}, and not the branch that is checked out.`;
  return [here, about?.text, ...chosen].filter(Boolean).join("\n");
}

/** An answer with what the user chose by hand, which counts more than what was found. */
export function withPicked(answer: Understood, picked: Record<string, boolean> = {}, related?: Related): Understood {
  const kept = (answer.projects ?? []).filter((p) => picked[p.name] !== false);
  const added = Object.keys(picked).filter((name) => picked[name] && !kept.some((p) => p.name === name));
  const named = (related?.uses ?? []).map((u) => u.name);
  if (Object.keys(picked).length + named.length === 0) return answer;
  return {
    ...answer,
    projects: [...kept, ...added.map((name) => ({ name, changes: false, why: "You chose it." }))],
    uses: [...new Set([...(answer.uses ?? []), ...named])],
  };
}
