import { useMemo } from "react";
import type { ProjectSummary } from "@/bindings";
import { StatusDot, statusWord } from "@/components/Status";
import { cn } from "@/lib/cn";
import { plural } from "@/lib/format";
import { drawn, layOut, LETTER, NODE } from "@/lib/linkMap";
import { useInSight } from "./useInSight";
import { aboutProject, type LinkEdge } from "./words";

/** Room for the arrows and the names at the edge. */
const EDGE = 4;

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
  // Those of the selected project last, so that no other line covers them.
  const lines = map.lines.map((line, i) => ({ ...line, ...edges[i]! })).sort((a, b) => Number(touches(a)) - Number(touches(b)));
  return (
    <section ref={box} aria-label="Map of the projects" className="linkmap scroll">
      <div className="relative" style={{ width: map.width + 2 * EDGE, height: map.height + 2 * EDGE }}>
        <svg aria-hidden className="absolute inset-0" width="100%" height="100%" viewBox={`${-EDGE} ${-EDGE} ${map.width + 2 * EDGE} ${map.height + 2 * EDGE}`}>
          <defs>
            {["", "on"].map((on) => (
              <marker key={on} id={`arrow${on}`} viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto-start-reverse">
                <path d="M0 0L8 4L0 8Z" className={cn("head", on)} />
              </marker>
            ))}
          </defs>
          {lines.map((line) => {
            const on = touches(line);
            const arrow = `url(#arrow${on ? "on" : ""})`;
            return (
              <path
                key={`${line.from} ${line.to}`}
                d={drawn(line.points)}
                className={cn("line", on && "on", line.isFound && "found")}
                markerStart={line.arrows.from ? arrow : undefined}
                markerEnd={line.arrows.to ? arrow : undefined}
              />
            );
          })}
          {lines.map((line) => (
            <g key={`${line.from} ${line.to}`}>
              <rect x={line.at.x - (line.label.length * LETTER) / 2 - 2} y={line.at.y - 8} width={line.label.length * LETTER + 4} height={16} className="behind" />
              <text x={line.at.x} y={line.at.y} className={cn("name", touches(line) && "on")}>{line.label}</text>
            </g>
          ))}
        </svg>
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
                    <b className="truncate">{name}</b>
                  </span>
                  <span className="truncate text-xs text-fg2">{about}</span>
                </button>
              </li>
            );
          })}
        </ul>
      </div>
    </section>
  );
}
