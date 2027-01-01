import { useId } from "react";
import { cn } from "@/lib/cn";
import { drawn, LETTER, type LinkMap, type MapLine } from "@/lib/linkMap";

/** Room for the arrows and the names at the edge of a map. */
export const MAP_EDGE = 4;

/** A line with the ends that have an arrow. */
export interface ArrowLine extends MapLine {
  arrows: { from: boolean; to: boolean };
  /** Something behind it does not fit. */
  isBroken?: boolean;
}

/**
 * The lines of a map with their arrows and names, below its boxes. They are for the eyes only, so the screen says the
 * same in words. Those that are `isOn` stand out and cover the others.
 */
export function MapLines<L extends ArrowLine>({ map, lines, isOn }: { map: Pick<LinkMap, "width" | "height">; lines: L[]; isOn: (line: L) => boolean }) {
  // Two maps on one screen must not share their arrows.
  const id = useId();
  const sorted = lines.toSorted((a, b) => Number(isOn(a)) - Number(isOn(b)));
  const [width, height] = [map.width + 2 * MAP_EDGE, map.height + 2 * MAP_EDGE];
  return (
    <svg aria-hidden className="absolute inset-0" width="100%" height="100%" viewBox={`${-MAP_EDGE} ${-MAP_EDGE} ${width} ${height}`}>
      <defs>
        {["", "on", "bad"].map((on) => (
          <marker key={on} id={`${id}${on}`} viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto-start-reverse">
            <path d="M0 0L8 4L0 8Z" className={cn("head", on)} />
          </marker>
        ))}
      </defs>
      {sorted.map((line) => {
        const on = isOn(line);
        const arrow = `url(#${id}${line.isBroken ? "bad" : on ? "on" : ""})`;
        return (
          <path
            key={`${line.from} ${line.to}`}
            d={drawn(line.points)}
            className={cn("line", on && "on", line.isFound && "found", line.isBroken && "bad")}
            markerStart={line.arrows.from ? arrow : undefined}
            markerEnd={line.arrows.to ? arrow : undefined}
          />
        );
      })}
      {sorted.filter((line) => line.label).map((line) => (
        <g key={`${line.from} ${line.to}`}>
          <rect x={line.at.x - (line.label.length * LETTER) / 2 - 2} y={line.at.y - 8} width={line.label.length * LETTER + 4} height={16} className="behind" />
          <text x={line.at.x} y={line.at.y} className={cn("name", isOn(line) && "on", line.isBroken && "bad")}>{line.label}</text>
        </g>
      ))}
    </svg>
  );
}
