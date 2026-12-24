import { useMemo } from "react";
import type { ProjectSummary } from "@/bindings";
import { MAP_EDGE as EDGE, MapLines } from "@/components/MapLines";
import { StatusDot, statusWord } from "@/components/Status";
import { cn } from "@/lib/cn";
import { plural } from "@/lib/format";
import { layOut, NODE } from "@/lib/linkMap";
import { useInSight } from "./useInSight";
import { aboutProject, type LinkEdge } from "./words";

/**
 * The projects and the lines between them. The lines are for the eyes only: the part beside the map says the same in
 * words, and every project is a button.
 */
export function LinkMapView({ projects, edges, counts, selected, onSelect }: {
  projects: ProjectSummary[];
  edges: LinkEdge[];
  /** How many links each project has. */
  counts: Map<string, number>;
  selected: string;
  onSelect: (projectId: string) => void;
}) {
  const map = useMemo(() => layOut(projects.map((p) => p.project.id), edges), [projects, edges]);
  const place = map.nodes.find((n) => n.id === selected);
  const box = useInSight<HTMLElement>(`${selected} ${place?.x} ${place?.y}`);
  const touches = (e: LinkEdge) => e.from === selected || e.to === selected;
  const lines = map.lines.map((line, i) => ({ ...line, ...edges[i]! }));
  return (
    <section ref={box} aria-label="Map of the projects" className="linkmap scroll">
      <div className="relative" style={{ width: map.width + 2 * EDGE, height: map.height + 2 * EDGE }}>
        <MapLines map={map} lines={lines} isOn={touches} />
        <ul>
          {map.nodes.map(({ id, x, y }) => {
            const summary = projects.find((p) => p.project.id === id);
            if (!summary) return null;
            const { name, status } = summary.project;
            const about = aboutProject(summary);
            return (
              <li key={id} className="absolute" style={{ left: x + EDGE, top: y + EDGE, ...NODE }}>
                <button
                  type="button"
                  className={cn("gnode h-full w-full cursor-pointer text-left", id === selected && "picked")}
                  aria-pressed={id === selected}
                  aria-label={`${name}, ${statusWord[status]}, ${plural(counts.get(id) ?? 0, "link")}`}
                  title={name}
                  onClick={() => onSelect(id)}
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <StatusDot status={status} />
                    <b dir="auto" className="truncate">{name}</b>
                  </span>
                  <span dir="auto" className="truncate text-xs text-fg2">{about}</span>
                </button>
              </li>
            );
          })}
        </ul>
      </div>
    </section>
  );
}
