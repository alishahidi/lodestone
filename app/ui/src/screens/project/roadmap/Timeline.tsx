import { StatusDot } from "@/components/Status";
import { cn } from "@/lib/cn";
import { useWidth } from "@/lib/useWidth";
import { axisOf, marksThatFit, placeOn, spanWords, type Axis, type Part } from "@/lib/timeline";

/** Closer to the end than this the word "Now" has no room. In percent. */
const LAST_MARK = 90;

function Bar({ part: { span, status }, axis, now }: { part: Part; axis: Axis; now: number }) {
  if (!span) return null;
  const left = placeOn(axis, span.from);
  const width = placeOn(axis, span.until ?? now) - left;
  // A short run is still a mark that can be seen, also at the very end.
  return (
    <span
      aria-hidden
      className={cn("absolute top-1 h-2 rounded-sm", status === "done" ? "bg-done" : "bg-run")}
      style={{ left: `min(${left}%, 100% - 4px)`, width: `max(${width}%, 4px)` }}
    />
  );
}

/** When each milestone was worked on, from its first run to its last. */
export function Timeline({ parts, now }: { parts: Part[]; now: number }) {
  const [head, width] = useWidth<HTMLDivElement>();
  const axis = axisOf(parts.flatMap((p) => p.span ?? []), now);
  if (!axis) return <p className="text-fg2">Nothing was worked on yet. The timeline begins with the first run.</p>;
  const today = placeOn(axis, now);
  return (
    <section aria-label="Timeline" className="min-w-0">
      <div ref={head} aria-hidden className="relative ml-44 h-6">
        {marksThatFit(axis, width).map((m) => (
          <span key={m.at} className="absolute whitespace-nowrap text-xs text-fg3" style={{ left: `${placeOn(axis, m.at)}%` }}>
            {m.text}
          </span>
        ))}
      </div>
      <div className="relative">
        <ul>
          {parts.map((part) => (
            <li key={part.id} className="flex h-10 min-w-0 items-center gap-2 border-t border-line">
              <span className="flex w-42 shrink-0 items-center gap-2">
                <StatusDot status={part.status} />
                <span dir="auto" className="truncate" title={part.title}>{part.title}</span>
              </span>
              <span className="relative h-4 min-w-0 flex-1" title={spanWords(part.span, now)}>
                <span className={part.span ? "sr-only" : "text-xs leading-4 text-fg3"}>{spanWords(part.span, now)}</span>
                <Bar part={part} axis={axis} now={now} />
              </span>
            </li>
          ))}
        </ul>
        {axis.hasNow && (
          <div aria-hidden className="pointer-events-none absolute inset-y-0 right-0 left-44">
            <span className="absolute inset-y-0 border-l border-dashed border-fg2" style={{ left: `min(${today}%, 100% - 1px)` }} />
          </div>
        )}
      </div>
      {axis.hasNow && (
        <div aria-hidden className="relative ml-44 h-5">
          <span className="absolute pt-1 text-xs text-fg2" style={today > LAST_MARK ? { right: 0 } : { left: `${today}%` }}>
            Now
          </span>
        </div>
      )}
    </section>
  );
}
