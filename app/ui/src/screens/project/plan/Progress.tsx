import { useEffect, useRef, useState, type RefObject } from "react";
import type { Activity } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState } from "@/components/Feedback";
import { StatusLabel } from "@/components/Status";
import { WhatItDoes } from "@/components/WhatItDoes";
import { cn } from "@/lib/cn";
import { isAppError } from "@/lib/errors";
import { formatDuration } from "@/lib/format";
import { planningFailures, useCancelPlanning, useLastPlanRun, usePlanningRun, type PlanningStep } from "@/queries/hooks";
import { usePlanning, type RunProgress } from "@/stores/planning";

const doing: Record<PlanningStep, string> = {
  size: "Reading the project to size this",
  questions: "Reading the project to find what is unclear",
  documents: "Writing the rules, the requirements and the architecture",
  roadmap: "Writing the roadmap",
};

const retryReason = ({ status }: { status?: number | null }) =>
  status == null ? "The connection was lost" : `Anthropic could not answer (error ${status})`;

/** What Claude Code is doing at this moment, to follow the time. */
function activityText(activity: Activity): string {
  switch (activity.kind) {
    case "thinking":
      return "thinking";
    case "reading":
      return `reading ${activity.file}`;
    case "searching":
      return `looking for ${activity.pattern}`;
    case "editing":
      return `changing ${activity.file}`;
    case "running":
      return `running ${activity.command}`;
    case "using":
      return `using ${activity.tool}`;
    case "answering":
      return "handing in the answer";
    case "retrying":
      return `try ${activity.attempt} of ${activity.max}`;
  }
}

/** "1 min 20 s, reading invoice.py". Not in a live region: it changes every second. */
export function Elapsed({
  run,
  className = "pl-5 text-fg2 [overflow-wrap:anywhere]",
}: {
  run: { startedAt: number; activity?: Activity | null } | undefined;
  className?: string;
}) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  if (!run) return null;
  return (
    <span className={className}>
      {formatDuration(now - run.startedAt)}
      {run.activity && `, ${activityText(run.activity)}`}
    </span>
  );
}

/** What a run does, in words. `work` is what it does when nothing went wrong. */
export function progressText(run: RunProgress | undefined, work: string): string {
  // Said without the number of the try: a screen reader would read out every one.
  if (run?.activity.kind === "retrying") return `${retryReason(run.activity)}. Trying again`;
  return (run?.attempt ?? 1) > 1 ? "The first answer could not be used. Asking once more" : work;
}

/** What Claude Code is doing for the plan, in words. */
export function useProgressText(projectId: string, step: PlanningStep): string {
  return progressText(usePlanning((s) => s.runs[projectId]), doing[step]);
}

/** What Claude Code is doing, and the way to stop it. Mounted only during a run, so "Stopping" is forgotten after it. */
export function Progress({ projectId, step }: { projectId: string; step: PlanningStep }) {
  const cancel = useCancelPlanning(projectId);
  const run = usePlanning((s) => s.runs[projectId]);
  const stopping = cancel.isPending || cancel.isSuccess;
  return (
    <>
      <div className="flex min-w-0 flex-1 flex-col">
        <StatusLabel status="in_progress" className="whitespace-normal">
          {useProgressText(projectId, step)}
        </StatusLabel>
        <Elapsed run={run} />
      </div>
      <Button className="ml-auto self-start" busy={stopping} onClick={() => cancel.mutate()}>
        Cancel
      </Button>
      <WhatItDoes key={run?.run_id} runId={run?.run_id} isLive className="basis-full pl-5" />
    </>
  );
}

/** The log of the last planning, for after it: also when it failed, and after the window was loaded again. */
export function LastLog({ projectId }: { projectId: string }) {
  const isRunning = usePlanningRun(projectId)?.status === "pending";
  const last = useLastPlanRun(projectId, isRunning).data;
  if (isRunning || !last) return null;
  return <WhatItDoes key={last.id} runId={last.id} isLive={false} />;
}

/** Moves the focus to an element that stays, when the button that had it goes as a run starts or ends. */
export function useFocusAfterRun(running: boolean, stays: RefObject<HTMLElement | null>) {
  const before = useRef(running);
  useEffect(() => {
    const now = document.activeElement;
    // The start of the screen is where a dialog leaves it, when the button that opened it is gone.
    if (before.current !== running && (now === document.body || now?.id === "main")) stays.current?.focus();
    before.current = running;
  }, [running, stays]);
}

/** A run that this window does not know, because it was loaded again: it can only be stopped. */
function UnknownRun({ projectId }: { projectId: string }) {
  const cancel = useCancelPlanning(projectId);
  if (cancel.isSuccess) return <p>It was stopped. Try again.</p>;
  return (
    <Button className="self-start" busy={cancel.isPending} onClick={() => cancel.mutate()}>
      Stop that run
    </Button>
  );
}

/** Why the project's latest planning run failed. Nothing when it did not, or when the user stopped it. */
export function RunError({ projectId }: { projectId: string }) {
  const run = usePlanningRun(projectId);
  if (run?.status !== "error" || (isAppError(run.error) && run.error.code === "cancelled")) return null;
  return (
    <>
      <ErrorState title={planningFailures[run.step]} error={run.error} />
      {isAppError(run.error) && run.error.code === "busy" && <UnknownRun projectId={projectId} />}
    </>
  );
}

/** A title that takes the focus when the button that led to it is gone. */
export function StepTitle({ children, className }: { children: string; className?: string }) {
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (document.activeElement === document.body) title.current?.focus();
  }, []);
  return (
    <h2 ref={title} tabIndex={-1} className={cn("text-base font-bold", className)}>
      {children}
    </h2>
  );
}
