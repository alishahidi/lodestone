import { useEffect, useRef } from "react";
import { Button } from "@/components/Button";
import { StatusLabel } from "@/components/Status";
import { useCancelPlanning, type PlanningStep } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";

const doing: Record<PlanningStep, string> = {
  size: "Reading the project to size this",
  questions: "Reading the project to find what is unclear",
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

/** A title that takes the focus when the button that led to it is gone. */
export function StepTitle({ children }: { children: string }) {
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (document.activeElement === document.body) title.current?.focus();
  }, []);
  return (
    <h2 ref={title} tabIndex={-1} className="text-base font-bold">
      {children}
    </h2>
  );
}
