import { useEffect, useMemo, useRef, useState } from "react";
import { cn } from "@/lib/cn";
import { formatDuration } from "@/lib/format";
import { readable, told } from "@/lib/runLog";
import { useRunLog } from "@/queries/hooks";
import { Button } from "./Button";
import { LogStream } from "./LogStream";
import { Linked } from "./Markdown";

/** So many of the newest lines show before the reader asks for all. */
const NEWEST = 4;
/** After so long without a sign of life the reader is told that it still goes on. */
const QUIET_MS = 30_000;

/** Says that a run goes on although it is silent. Mounted anew with each new line, so it counts from that one. */
function Quiet() {
  const [since] = useState(Date.now);
  const [now, setNow] = useState(since);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  if (now - since < QUIET_MS) return null;
  return <p className="text-xs text-fg2">{`It still works. The last sign came ${formatDuration(now - since)} ago. Long thinking is silent.`}</p>;
}

/**
 * What Claude Code says and does in a run that belongs to no task, as it happens: the newest lines, and all of them on request.
 * After the run it is closed at first, and the whole log can still be read.
 */
export function WhatItDoes({ taskId = "no-task", runId, isLive, className }: { /** The task of the run, when it has one. */ taskId?: string; runId: string | null | undefined; isLive: boolean; className?: string }) {
  const [isAll, setAll] = useState(false);
  const toggle = useRef<HTMLButtonElement>(null);
  const log = useRunLog(taskId, runId ?? "", isLive, Boolean(runId));
  const lines = useMemo(() => readable(log.data?.lines ?? [], log.data?.dropped), [log.data]);
  if (!runId) return null;
  if (!isLive && lines.length === 0) return null;
  const newest = isLive ? lines.slice(-NEWEST) : [];
  return (
    <section aria-label="What Claude Code does" className={cn("flex min-w-0 flex-col gap-2", className)}>
      {!isAll && isLive && (
        <ol className="flex min-w-0 flex-col gap-1 border-l border-line2 pl-3" data-newest>
          {lines.length === 0 && <li className="text-fg2">{log.isError ? "Its log cannot be read now. It goes on." : "It has begun. Its first words come in a moment."}</li>}
          {newest.map((line) => (
            <li key={line.id} dir="auto" className="appear flex min-w-0 gap-2">
              <span className={cn("line-clamp-3 min-w-0 wrap-anywhere", line.tone !== "say" && "text-fg2")}>
                <Linked text={told(line)} />
              </span>
            </li>
          ))}
        </ol>
      )}
      {isLive && <Quiet key={lines.length} />}
      {isAll && <LogStream tools lines={lines} label="What Claude Code did" style={{ maxHeight: "50vh" }} />}
      {lines.length > 0 && (
        <Button ref={toggle} variant="quiet" className="self-start" aria-expanded={isAll} onClick={() => setAll(!isAll)}>
          {isAll ? "Hide the log" : isLive ? "Show the whole log" : "What Claude Code did"}
        </Button>
      )}
    </section>
  );
}
