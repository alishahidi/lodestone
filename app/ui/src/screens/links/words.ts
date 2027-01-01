import type { FitState, FoundLink, LinkCall, LinkCalls, LinkKind, Project, ProjectLink, ProjectSummary } from "@/bindings";
import { plural } from "@/lib/format";
import type { MapEdge } from "@/lib/linkMap";
import { statusWord, type Status } from "@/components/Status";

/** The kinds of link, in the words of a form: "web-app calls the API of billing-api". */
export const kinds: [LinkKind, string][] = [
  ["library", "uses code of"],
  ["api", "calls the API of"],
  ["events", "gets events from"],
  ["shared_config", "reads the configuration of"],
];

/** What the other project of a link is to this one. It comes after the other one's name. */
export function relation(link: ProjectLink, projectId: string): string {
  const gives = link.from_id === projectId;
  switch (link.kind) {
    case "library":
      return gives ? "uses it as a library" : "is a library it uses";
    case "api":
      return gives ? "calls its API" : "is an API it calls";
    case "events":
      return gives ? "gets events from it" : "sends events to it";
    case "shared_config":
      return gives ? "reads its config" : "shares config with it";
  }
}

const labels: Record<LinkKind, string> = { library: "library", api: "calls API", events: "events", shared_config: "config" };

/** Whether the arrow of a link points at the one who gives: a call goes there, everything else comes from there. */
const goesBack = (kind: LinkKind) => kind === "api";

/** A line of the map, with its links. */
export interface LinkEdge extends MapEdge {
  /** Where it has an arrow. */
  arrows: { from: boolean; to: boolean };
  /** Something behind it does not fit any more. */
  isBroken: boolean;
}

/** One line for each pair of projects. */
export function edgesOf(links: ProjectLink[], found: FoundLink[], broken: Set<string> = new Set()): LinkEdge[] {
  const pairs = new Map<string, { link: Pick<ProjectLink, "id" | "from_id" | "to_id" | "kind">; isFound: boolean }[]>();
  for (const [all, isFound] of [[links, false], [found, true]] as const) {
    for (const link of all) {
      const key = [link.from_id, link.to_id].sort().join(" ");
      pairs.set(key, [...(pairs.get(key) ?? []), { link, isFound }]);
    }
  }
  return [...pairs.values()].flatMap((all): LinkEdge[] => {
    const kept = all.filter((l) => !l.isFound);
    const shown = kept.length > 0 ? kept : all;
    const [first] = shown;
    if (!first) return [];
    // Who gives more stands first.
    const more = shown.filter((l) => l.link.from_id === first.link.from_id).length * 2 >= shown.length;
    const [from, to] = more ? [first.link.from_id, first.link.to_id] : [first.link.to_id, first.link.from_id];
    const pointsTo = shown.map(({ link }) => (goesBack(link.kind) ? link.from_id : link.to_id));
    const names = new Set(shown.map(({ link }) => labels[link.kind]));
    const label = names.size === 1 ? labels[first.link.kind] : plural(shown.length, "link");
    const isBroken = kept.some(({ link }) => broken.has(link.id));
    return [{ from, to, isBroken, isFound: kept.length === 0, label: kept.length === 0 ? `${label}?` : isBroken ? `✕ ${label}` : label, arrows: { from: pointsTo.includes(from), to: pointsTo.includes(to) } }];
  });
}

/** What is said about a use, for each state. */
export const fitWords = {
  missing: { status: "failed", word: "does not fit" },
  unclear: { status: "needs_human", word: "not sure" },
  has: { status: "done", word: "fits" },
} as const satisfies Record<FitState, { status: Status; word: string }>;

/** The links with something behind them that does not fit any more, each with how much. */
export const brokenIn = (calls: LinkCalls[] = []): Map<string, number> =>
  new Map(calls.map((c) => [c.link_id, c.calls.filter((one) => one.state === "missing").length] as const).filter(([, n]) => n > 0));

/** What Claude Code is asked for a use that does not fit. */
export const fixWords = (call: LinkCall, giver: string, user: string) =>
  `${call.words} Correct it in ${user}, at ${call.place}.${call.there ? ` ${giver} had it in ${call.there}.` : ""} Look first what ${giver} has instead of it, and change nothing in ${giver}.`;

/** The second line of a project on the map. */
export function aboutProject({ project, tasks_done, tasks_total }: ProjectSummary): string {
  return project.status === "running" && tasks_total > 0 ? `${tasks_done}/${tasks_total} tasks` : statusWord[project.status];
}

/** The name of a project, also of one that was deleted a moment ago. */
export const nameOf = (projects: Project[], id: string): string => projects.find((p) => p.id === id)?.name ?? "a deleted project";
