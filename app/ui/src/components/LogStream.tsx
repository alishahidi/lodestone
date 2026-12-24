import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { Button } from "./Button";
import { CopyButton } from "./CopyButton";
import { Input } from "./Field";
import { Select } from "./Select";
import { Linked } from "./Markdown";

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

/** From so many characters on, only the start of a line shows until the reader wants all of it. */
const LONG = 600;

type Filter = "all" | "words" | "commands" | "failed";
const filters: Record<Filter, { label: string; fits: (line: LogLine) => boolean }> = {
  all: { label: "Everything", fits: () => true },
  words: { label: "Only words", fits: (l) => l.kind === "Claude" || l.kind === "You" },
  commands: { label: "Only commands", fits: (l) => l.kind === "Bash" || l.kind === "out" },
  failed: { label: "Only errors", fits: (l) => l.kind === "failed" },
};

/** A tool of an MCP server is called "mcp__server__add_note". What it does is enough here, and the whole name is its title. */
const toolName = (kind: string) => kind.replace(/^mcp__.+?__/, "").replaceAll("_", " ");

function Text({ line, isAll, onToggle }: { line: LogLine; isAll: boolean; onToggle: () => void }) {
  const isLong = line.text.length > LONG;
  const text = isLong && !isAll ? `${line.text.slice(0, LONG)}…` : line.text;
  return (
    // Only words have a direction of their own. A command and its output go from left to right.
    <span className={line.tone || line.kind === "failed" ? "bidi whitespace-pre-wrap [overflow-wrap:anywhere]" : "whitespace-pre-wrap [overflow-wrap:anywhere]"}>
      <Linked text={text} />
      {isLong && (
        <>
          {" "}
          <button type="button" className="lk" aria-expanded={isAll} onClick={onToggle}>
            {isAll ? "Show less" : "Show all of it"}
          </button>
        </>
      )}
      {/* Not on the way of the keyboard, which would stop at every line. It has "Copy" above the log. */}
      <span className="absolute top-0 right-1 bg-raise opacity-0 group-hover:opacity-100">
        <CopyButton iconOnly tabIndex={-1} text={line.text} what="this line" />
      </span>
    </span>
  );
}

/**
 * A run's log, virtualised so 10,000 lines scroll like ten. It follows the end until the reader scrolls up. After
 * that the line at the top stays where it is, also when lines are added above it or taken away. With `tools`, it can be
 * searched and filtered.
 */
export function LogStream({ lines: all, label = "Log", style, tools = false }: { lines: LogLine[]; label?: string; style?: CSSProperties; tools?: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const [isAway, setAway] = useState(false);
  const [whole, setWhole] = useState<ReadonlySet<string>>(() => new Set());
  const [words, setWords] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const wanted = words.trim().toLowerCase();
  const lines = useMemo(
    () => (wanted || filter !== "all" ? all.filter((l) => filters[filter].fits(l) && l.text.toLowerCase().includes(wanted)) : all),
    [all, wanted, filter],
  );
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

  const toEnd = () => {
    follow.current = true;
    setAway(false);
    v.scrollToIndex(lines.length - 1, { align: "end" });
    // The button goes away.
    box.current?.focus();
  };
  const toggle = (id: string) => {
    // Its reader is at this line, not at the end.
    follow.current = false;
    const next = new Set(whole);
    if (!next.delete(id)) next.add(id);
    setWhole(next);
  };

  const log = (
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
        setAway(!follow.current);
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
              className={l.tone ? `ln group ${l.tone}` : "ln group"}
              style={{ position: "absolute", top: 0, left: 0, right: 0, transform: `translateY(${item.start}px)` }}
            >
              <span>{l.time}</span>
              <span className="truncate" title={l.kind}>{toolName(l.kind)}</span>
              <Text line={l} isAll={whole.has(l.id)} onToggle={() => toggle(l.id)} />
            </div>
          );
        })}
      </div>
    </div>
  );
  const back = isAway && (
    <Button variant="quiet" className="shrink-0 self-end" onClick={toEnd}>
      Back to the end
    </Button>
  );
  if (!tools) {
    return (
      <>
        {log}
        {back}
      </>
    );
  }
  return (
    <div className="flex min-h-0 min-w-0 flex-col gap-2">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <Input className="min-w-30 flex-1 basis-40" type="search" aria-label="Search in the log" placeholder="Search in the log" value={words} onChange={(e) => setWords(e.target.value)} />
        <Select className="w-auto!" aria-label="Lines of the log" value={filter} options={(Object.keys(filters) as Filter[]).map((value) => ({ value, label: filters[value].label }))} onChange={setFilter} />
        <CopyButton variant="quiet" text={lines.map((l) => `${l.time} ${l.kind} ${l.text}`).join("\n")} what="these lines" />
        <span role="status" className="text-xs text-fg2">
          {(wanted || filter !== "all") && `${lines.length} of ${all.length} lines`}
        </span>
      </div>
      {log}
      {back}
    </div>
  );
}
