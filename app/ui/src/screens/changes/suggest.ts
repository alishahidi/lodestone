import type { Project, ProjectLink } from "@/bindings";
import { relation } from "../links/words";

const escaped = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Whether a text names a project. "web app" also stands for `web-app`, but "web-app-old" is another one. */
export function isNamed(text: string, name: string): boolean {
  const words = name.split(/[\s_-]+/).filter(Boolean).map(escaped);
  if (words.length === 0) return false;
  return new RegExp(`(?<![\\p{L}\\p{N}_-])${words.join("[\\s_-]+")}(?![\\p{L}\\p{N}_]|-[\\p{L}\\p{N}])`, "iu").test(text);
}

/** What a request says about a project. */
export interface Hint {
  why: string;
  isChosen: boolean;
}

/**
 * The projects that a request is probably about, by id. Those that it names are chosen. When it names only one, those
 * linked to it are chosen too: nobody else can know that they are touched.
 */
export function suggest(request: string, projects: Project[], links: ProjectLink[]): Map<string, Hint> {
  const named = projects.filter((p) => isNamed(request, p.name));
  const hints = new Map<string, Hint>(named.map((p) => [p.id, { why: "named in the request", isChosen: true }]));
  for (const { id } of projects) {
    if (hints.has(id)) continue;
    const other = named.map((n) => ({ name: n.name, link: links.find((l) => [l.from_id, l.to_id].includes(id) && [l.from_id, l.to_id].includes(n.id)) })).find((o) => o.link);
    if (other?.link) hints.set(id, { why: `${other.name} ${relation(other.link, id)}`, isChosen: named.length === 1 });
  }
  return hints;
}
