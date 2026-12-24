import { useEffect, useState } from "react";
import { formatDuration } from "@/lib/format";
import { useLate } from "@/lib/useLate";
import { StatusLabel } from "./Status";

/** The time since `since`. Not in a live region: it changes every second. */
function Since({ since }: { since: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return <span className="text-fg2">{formatDuration(Math.max(0, now - since))}</span>;
}

/** What Claude Code does now for something that the user asked for, and for how long already. Nothing when it does nothing. */
export function Working({ of, children }: { of: { isPending: boolean; submittedAt: number }; children: string }) {
  const shows = useLate(of.isPending);
  return (
    <span className="inline-flex min-w-0 flex-wrap items-center gap-x-2 empty:hidden">
      {shows && (
        <>
          <StatusLabel status="in_progress" className="appear whitespace-normal">{`Claude Code ${children}`}</StatusLabel>
          <Since since={of.submittedAt} />
        </>
      )}
    </span>
  );
}
