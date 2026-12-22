import { useEffect, useRef, type RefObject } from "react";
import { Button } from "@/components/Button";
import { ErrorState } from "@/components/Feedback";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { isAppError } from "@/lib/errors";
import { planningFailures, useCancelPlanning, usePlanningRun, type PlanningStep } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";

const doing: Record<PlanningStep, string> = {
  size: "Reading the project to size this",
  questions: "Reading the project to find what is unclear",
  documents: "Writing the rules, the requirements and the architecture",
  roadmap: "Writing the roadmap",
};

/** What Claude Code is doing for the plan, in words. */
export function useProgressText(projectId: string, step: PlanningStep): string {
  const attempt = usePlanning((s) => s.attempts[projectId] ?? 1);
  return attempt > 1 ? "The first answer could not be used. Asking once more" : doing[step];
}

/** What Claude Code is doing, and the way to stop it. Mounted only during a run, so "Stopping" is forgotten after it. */
export function Progress({ projectId, step }: { projectId: string; step: PlanningStep }) {
  const cancel = useCancelPlanning(projectId);
  const stopping = cancel.isPending || cancel.isSuccess;
  return (
    <>
      <StatusLabel status="in_progress" className="whitespace-normal">
        {useProgressText(projectId, step)}
      </StatusLabel>
      <Button className="ml-auto" disabled={stopping} onClick={() => cancel.mutate()}>
        {stopping ? "Stopping" : "Cancel"}
      </Button>
    </>
  );
}

/** Moves the focus to an element that stays, when the button that had it goes as a run starts or ends. */
export function useFocusAfterRun(running: boolean, stays: RefObject<HTMLElement | null>) {
  const before = useRef(running);
  useEffect(() => {
    if (before.current !== running && document.activeElement === document.body) stays.current?.focus();
    before.current = running;
  }, [running, stays]);
}

/** A run that this window does not know, because it was loaded again: it can only be stopped. */
function UnknownRun({ projectId }: { projectId: string }) {
  const cancel = useCancelPlanning(projectId);
  if (cancel.isSuccess) return <p>It was stopped. Try again.</p>;
  return (
    <Button className="self-start" disabled={cancel.isPending} onClick={() => cancel.mutate()}>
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
