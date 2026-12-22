import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useRef, type CSSProperties } from "react";

/** One line of a run's log. */
export interface LogLine {
  id: string;
  /** Time, for example "14:02:11". */
  time: string;
  /** Kind, for example "read" or "bash". */
  kind: string;
  text: string;
  /** `say` for the assistant's words, `you` for the user's, `sub` for a sub-step. */
  tone?: "say" | "you" | "sub";
}

/**
 * A run's log, virtualised so 10,000 lines scroll like ten. It follows the end until the reader scrolls up. After
 * that the line at the top stays where it is, also when lines are added above it or taken away.
 */
export function LogStream({ lines, label = "Log", style }: { lines: LogLine[]; label?: string; style?: CSSProperties }) {
  const box = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  // eslint-disable-next-line react-hooks/incompatible-library -- TanStack Virtual returns fresh functions by design.
  const v = useVirtualizer({
    count: lines.length,
    getScrollElement: () => box.current,
    estimateSize: () => 20,
    getItemKey: useCallback((i: number) => lines[i]?.id ?? i, [lines]),
    anchorTo: "end",
    overscan: 12,
  });

  useEffect(() => {
    if (follow.current && lines.length) v.scrollToIndex(lines.length - 1, { align: "end" });
  }, [lines, v]);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    // What stands below the log can take room from it. The end stays in view then too.
    const observer = new ResizeObserver(() => {
      if (follow.current) el.scrollTop = el.scrollHeight;
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  return (
    <div
      ref={box}
      className="log"
      role="log"
      aria-label={label}
      tabIndex={0}
      style={style}
      onScroll={(e) => {
        const el = e.currentTarget;
        follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      }}
    >
      <div style={{ height: v.getTotalSize(), position: "relative" }}>
        {v.getVirtualItems().map((item) => {
          const l = lines[item.index];
          if (!l) return null;
          return (
            <div
              key={l.id}
              data-index={item.index}
              ref={v.measureElement}
              className={l.tone ? `ln ${l.tone}` : "ln"}
              style={{ position: "absolute", top: 0, left: 0, right: 0, transform: `translateY(${item.start}px)` }}
            >
              <span>{l.time}</span>
              <span>{l.kind}</span>
              <span className="whitespace-pre-wrap [overflow-wrap:anywhere]">{l.text}</span>
            </div>
          );
        })}
      </div>
    </div>
  );
}
