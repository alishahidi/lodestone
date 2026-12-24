import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import type { Permission } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { LoadingState } from "@/components/Feedback";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { formatClock, plural } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { useSettled } from "@/lib/useSettled";
import { useAnswerPermission, usePermissionRule } from "@/queries/hooks";

const whatOf = (tool: string) => (tool === "Bash" ? "to run a command" : `to use ${tool}`);

function Ask({ ask, more, className, named }: { ask: Permission; more: number; className?: string; named?: boolean }) {
  const answer = useAnswerPermission();
  const settled = useSettled();
  const [always, setAlways] = useState(false);
  // The buttons go when the next look at the work no longer has the question.
  const busy = !settled || answer.isPending || answer.isSuccess;
  // Not `disabled`: that would lose the focus.
  const reply = (allow: boolean) => ({ "aria-disabled": busy, onClick: () => busy || answer.mutate({ id: ask.id, allow }) });
  return (
    <section className={cn("flex min-w-0 flex-col gap-2 bg-warnbg p-3", className)} aria-label={`${ask.task_key} asks`}>
      <StatusLabel status="needs_human">
        {named ? (
          <span>
            <Link className="lk font-bold" to={taskPath({ id: ask.task_id, project_id: ask.project_id })}>
              {ask.task_key}
            </Link>
            {` asks ${whatOf(ask.tool)}`}
          </span>
        ) : (
          `Asks ${whatOf(ask.tool)}`
        )}
      </StatusLabel>
      <pre className="scroll max-h-40 text-xs whitespace-pre-wrap [overflow-wrap:anywhere]" tabIndex={0} aria-label="What it wants to do">
        {ask.what}
      </pre>
      <p className="text-xs text-fg2">
        {ask.why} Without an answer by {formatClock(ask.until).slice(0, 5)}, it goes on without this.
      </p>
      <div className="flex flex-wrap items-center gap-2">
        <Button variant="primary" {...reply(true)}>
          Allow once
        </Button>
        <Button {...reply(false)}>Deny</Button>
        {ask.tool === "Bash" && (
          <Button variant="quiet" aria-disabled={busy} onClick={() => busy || setAlways(true)}>
            Always allow…
          </Button>
        )}
        {always && (
          <Always
            ask={ask}
            onClose={() => setAlways(false)}
            onKeep={() => {
              setAlways(false);
              answer.mutate({ id: ask.id, allow: true, always: true });
            }}
          />
        )}
        {more > 0 && <span className="text-xs text-fg2">{plural(more, "more question")} after this</span>}
      </div>
    </section>
  );
}

/** Shows the exact rule before it is kept. */
function Always({ ask, onClose, onKeep }: { ask: Permission; onClose: () => void; onKeep: () => void }) {
  const rule = usePermissionRule(ask.id);
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={`Always allow this in ${ask.project}?`}
      description="Every session in this project may then run exactly this command in its task's folder without asking, also when the files that it uses have changed. What the guard forbids stays forbidden. You can remove it in the project's settings."
      footer={
        <>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!rule.data} onClick={onKeep}>
            Always allow
          </Button>
        </>
      }
    >
      {rule.isPending ? (
        <LoadingState label="Looking for the rule" rows={1} />
      ) : rule.isError ? (
        <p role="alert">{errorMessage(rule.error)}</p>
      ) : rule.data ? (
        <pre className="code" tabIndex={0} aria-label="The rule">
          {rule.data}
        </pre>
      ) : (
        <p>There is no safe rule for this, because it is a chain of commands, or not all of it is known before it runs. You can allow it once.</p>
      )}
    </Dialog>
  );
}

/**
 * What a session wants to do and only the user can judge. It waits for the answer. One question shows at a time.
 * With `announce`, a screen reader hears of each; elsewhere the sidebar says it. With `named`, it says which task asks.
 */
export function Asks({ asks, className, announce, named }: { asks: Permission[]; className?: string; announce?: boolean; named?: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const hadFocus = useRef(false);
  const first = asks[0];
  useEffect(() => {
    // The question that had the keyboard is gone, so it goes on from what the question was part of.
    if (hadFocus.current && document.activeElement === document.body) {
      box.current?.closest<HTMLElement>("article, [role=dialog]")?.focus();
    }
    hadFocus.current = false;
  }, [first?.id]);
  return (
    <div
      ref={box}
      className="min-w-0 shrink-0"
      onFocus={() => (hadFocus.current = true)}
      // Without a next element, the one with the focus was taken away.
      onBlur={(e) => (hadFocus.current = e.relatedTarget === null)}
    >
      {announce && (
        <p role="status" className="sr-only">
          {first && `${first.task_key} asks ${whatOf(first.tool)}`}
        </p>
      )}
      {first && <Ask key={first.id} ask={first} more={asks.length - 1} className={className} named={named} />}
    </div>
  );
}
