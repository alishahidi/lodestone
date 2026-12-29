import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** How the mark of a point looks. A word beside it always says the same. */
export type Dot = "you" | "now" | "ask" | "full" | "bad" | "plain";

/**
 * One point of the line. With `isAside` the second line runs beside it. `leaves` bends out of the line into the safe copy, and
 * `returns` comes back, or ends beside it when the copy was put away.
 */
export function Point({ dot = "plain", isAside = false, bend, isFirst = false, isLast = false, label, children }: {
  dot?: Dot;
  isAside?: boolean;
  bend?: "leaves" | "returns" | "ends";
  isFirst?: boolean;
  isLast?: boolean;
  label?: string;
  children: ReactNode;
}) {
  return (
    <li className={cn("pt", isAside && "aside", bend === "leaves" && "leaves", (bend === "returns" || bend === "ends") && "returns", isFirst && "begins", isLast && "ends")} aria-label={label}>
      <div className="g" aria-hidden>
        <i className="m" />
        {(isAside || bend === "leaves") && <i className="k" />}
        {bend === "leaves" && <svg><path d="M10 0C10 16 26 10 26 28" /></svg>}
        {bend === "returns" && <svg><path d="M26 0C26 16 10 10 10 26" /></svg>}
        {bend !== "leaves" && <span className={cn("dot", dot !== "plain" && dot)} />}
      </div>
      <div className="c">{children}</div>
    </li>
  );
}
