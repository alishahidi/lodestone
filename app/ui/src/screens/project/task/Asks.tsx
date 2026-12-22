import { useRef } from "react";
import type { Permission } from "@/bindings";
import { Button } from "@/components/Button";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { formatClock } from "@/lib/format";
import { useAnswerPermission } from "@/queries/hooks";

function Ask({ ask, className }: { ask: Permission; className?: string }) {
  const answer = useAnswerPermission();
  // The buttons go when the next look at the work no longer has the question.
  const busy = answer.isPending || answer.isSuccess;
  const what = ask.tool === "Bash" ? "Asks to run a command" : `Asks to use ${ask.tool}`;
  const box = useRef<HTMLElement>(null);
  const reply = (allow: boolean) =>
    answer.mutate(
      { id: ask.id, allow },
      // The buttons are about to go, so the keyboard goes on from what they are part of.
      { onSuccess: () => box.current?.closest<HTMLElement>("article, [role=dialog]")?.focus() },
    );
  return (
    <section ref={box} className={cn("flex min-w-0 flex-col gap-2 bg-warnbg p-3", className)} aria-label={`${ask.task_key} asks`}>
      <StatusLabel status="needs_human">{what}</StatusLabel>
      <pre className="scroll max-h-40 text-xs whitespace-pre-wrap [overflow-wrap:anywhere]" tabIndex={0} aria-label="What it wants to do">
        {ask.what}
      </pre>
      <p className="text-xs text-fg2">
        {ask.why} Without an answer by {formatClock(ask.until).slice(0, 5)}, it goes on without this.
      </p>
      {answer.error && (
        <p className="text-xs text-failed" role="alert">
          {errorMessage(answer.error)}
        </p>
      )}
      <div className="flex items-center gap-2">
        <Button variant="primary" disabled={busy} onClick={() => reply(true)}>
          Allow once
        </Button>
        <Button disabled={busy} onClick={() => reply(false)}>
          Deny
        </Button>
      </div>
    </section>
  );
}

/** What a session wants to do and only the user can judge. It waits for the answer. */
export function Asks({ asks, className }: { asks: Permission[]; className?: string }) {
  return (
    // It is there before the first question, so that a screen reader hears of each.
    <div role="status" className="min-w-0 shrink-0 empty:hidden">
      {asks.map((ask) => (
        <Ask key={ask.id} ask={ask} className={className} />
      ))}
    </div>
  );
}
