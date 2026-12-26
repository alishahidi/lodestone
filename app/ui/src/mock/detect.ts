/** What belongs to a message, in the browser's stand-in: the open project, its links, the branches and words that are named. */
import type { LibraryItem, Project, Related, RelatedProject } from "@/bindings";
import type { MockLinks } from "./links";

interface Around {
  /** The last used first. */
  projects: Project[];
  links: MockLinks;
  branchesOf: (projectId: string) => { name: string; is_current: boolean }[];
  items: LibraryItem[];
}

const has = (text: string, name: string) => text.toLowerCase().split(/[\s,;:!?()]+/).includes(name.toLowerCase());

export function detect({ projects, links, branchesOf, items }: Around, open: string | null, text: string): Related {
  const named = projects.find((p) => has(text, p.name));
  const own = projects.find((p) => p.id === open) ?? named ?? projects[0];
  if (!own) return { project: null, others: [], branches: [], uses: [], document: null };
  const why = own.id === open ? "It is the project that is open." : own === named ? "You name it." : "You worked on it last.";
  const linked = [
    ...links.links.map((l) => ({ ...l, is_on: true, why: `${l.title}.` })),
    ...links.found.map((l) => ({ ...l, is_on: l.confidence === "high" })),
  ];
  const others = projects.flatMap((p): RelatedProject[] => {
    if (p === own) return [];
    if (has(text, p.name)) return [{ id: p.id, name: p.name, is_on: true, is_linked: false, why: "You name it." }];
    const link = linked.find((l) => (l.from_id === own.id && l.to_id === p.id) || (l.to_id === own.id && l.from_id === p.id));
    return link ? [{ id: p.id, name: p.name, is_on: link.is_on, is_linked: true, why: link.why }] : [];
  });
  return {
    project: { id: own.id, name: own.name, is_on: true, is_linked: false, why },
    others: others.toSorted((a, b) => Number(b.is_on) - Number(a.is_on)),
    branches: branchesOf(own.id)
      .map((b) => ({ name: b.name, is_here: b.is_current, is_named: has(text, b.name) }))
      .filter((b) => b.is_here || b.is_named)
      .toSorted((a, b) => Number(b.is_here) - Number(a.is_here)),
    uses: items.filter((i) => i.enabled && i.body.kind !== "rule" && has(text, `/${i.name}`)).map((i) => ({ id: i.id, name: i.name, kind: i.body.kind })),
    document: /\b(create|write|make) (a |the )?doc(ument)?\b/i.exec(text)?.[0] ?? null,
  };
}
