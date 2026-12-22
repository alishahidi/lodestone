import { useEffect, useRef } from "react";
import { useLocation } from "react-router";
import type { JobSize, PlanDraft, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { cn } from "@/lib/cn";
import { errorMessage, isAppError } from "@/lib/errors";
import { formatEstimate } from "@/lib/format";
import {
  useAskQuestions,
  useHealth,
  usePlanningRun,
  useSetPlanSize,
  useSizeRequest,
  type PlanningStep,
} from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { RequestBox } from "../RequestBox";
import { Progress, useProgressText } from "./Progress";

const sizes: { size: JobSize; label: string; what: string }[] = [
  { size: "small", label: "Small", what: "One task, runs now" },
  { size: "medium", label: "Medium", what: "3 to 8 tasks, then you approve" },
  { size: "large", label: "Large", what: "Questions, documents and a roadmap, then you approve" },
];

/** What Lodestone answered, and the size to plan for, which the user can change. */
function SizeChoice({ draft, disabled }: { draft: PlanDraft; disabled: boolean }) {
  const setSize = useSetPlanSize(draft.project_id);
  const chosen = setSize.isPending ? setSize.variables : draft.size;
  return (
    <Section
      title={`Lodestone sizes this as ${draft.answer.size}`}
      action={<span className="text-fg3">You can change it</span>}
    >
      <div role="radiogroup" aria-label="Size">
        {sizes.map(({ size, label, what }) => (
          <label key={size} className={cn("li ck min-h-14 px-2", chosen === size && "picked")}>
            <input
              type="radio"
              name="size"
              checked={chosen === size}
              disabled={disabled}
              onChange={() => setSize.mutate(size)}
            />
            <span className="min-w-0 flex-1">
              <b>{label}</b>
              <span className="block text-fg2">{what}</span>
            </span>
            <span className="shrink-0 text-xs text-fg3">
              about {formatEstimate(draft.answer.token_estimates[size])} tokens
            </span>
          </label>
        ))}
      </div>
      {setSize.error && (
        <p role="alert" className="py-2 text-failed">
          The size was not changed. {errorMessage(setSize.error)}
        </p>
      )}
    </Section>
  );
}

function Reasons({ draft }: { draft: PlanDraft }) {
  return (
    <Section title={`Why ${draft.answer.size}`}>
      <ul>
        {draft.answer.reasons.map((reason, i) => (
          <li key={i} className="li [overflow-wrap:anywhere]">
            {reason}
          </li>
        ))}
      </ul>
    </Section>
  );
}

/** What comes after the size: for a large request, the questions. */
function NextStep({ draft, changed }: { draft: PlanDraft; changed: boolean }) {
  const claudeMissing = useHealth().data?.claude.found === false;
  const ask = useAskQuestions(draft.project_id);
  const showView = usePlanning((s) => s.showView);
  if (draft.size !== "large") {
    return <p className="text-fg2">Lodestone cannot plan the work itself yet. Your request and its size are kept.</p>;
  }
  if (draft.questions?.length === 0) {
    return <p className="text-fg2">Nothing is unclear, so there are no questions. Lodestone cannot write the plan yet.</p>;
  }
  const asked = Boolean(draft.questions);
  return (
    <Button
      variant="primary"
      className="self-end"
      disabled={changed || (claudeMissing && !asked)}
      onClick={() => (asked ? showView(draft.project_id, "questions") : ask.mutate(undefined))}
    >
      Continue to questions
    </Button>
  );
}

const failures: Record<PlanningStep, string> = {
  size: "Could not size this request",
  questions: "Could not find the questions",
};

/** A project's request: written, sized by Claude Code, and the size the user wants. */
export function RequestStep({ project, draft }: { project: Project; draft: PlanDraft | null }) {
  const box = useRef<HTMLTextAreaElement>(null);
  const cameFromComposer = (useLocation().state as { sizing?: boolean } | null)?.sizing === true;
  const claudeMissing = useHealth().data?.claude.found === false;
  const run = usePlanningRun(project.id);
  const sizeRequest = useSizeRequest(project.id);
  const written = usePlanning((s) => s.texts[project.id]);
  const setText = usePlanning((s) => s.setText);

  const running = run?.status === "pending";
  const sizing = running && run.step === "size";
  const progress = useProgressText(project.id, run?.step ?? "size");
  const text = written ?? draft?.request ?? "";
  const changed = text.trim() !== (draft?.request ?? "");
  const failed = run?.status === "error" && !(isAppError(run.error) && run.error.code === "cancelled");
  const shown = sizing ? null : draft;

  // The button that had the focus is gone once a run starts or stops. The box is always there.
  useEffect(() => {
    if (cameFromComposer) box.current?.focus();
  }, [cameFromComposer]);
  const start = () => {
    box.current?.focus();
    sizeRequest.mutate(text);
  };
  const wasRunning = useRef(running);
  useEffect(() => {
    if (wasRunning.current && !running && document.activeElement === document.body) box.current?.focus();
    wasRunning.current = running;
  }, [running]);

  return (
    <div className="cols grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)] gap-10">
      <div className="flex min-w-0 flex-col gap-4">
        <RequestBox text={text} onChange={(t) => setText(project.id, t)} readOnly={running} inputRef={box}>
          {sizing && <Progress projectId={project.id} step="size" />}
          {!running && (changed || !draft) && (
            <>
              <span className="min-w-0 flex-1 text-fg2">
                {draft
                  ? "The request changed after it was sized."
                  : "Claude Code reads the project. It changes nothing."}
              </span>
              <Button variant="primary" disabled={claudeMissing || !text.trim()} onClick={start}>
                {draft ? "Size again" : "Size this request"}
              </Button>
            </>
          )}
        </RequestBox>
        {/* Always there, because a screen reader only reads changes of a region it already knows. */}
        <p role="status" className="sr-only">
          {running ? progress : draft && `Sized as ${draft.answer.size}`}
        </p>
        {failed && <ErrorState title={failures[run.step]} error={run.error} />}
        {shown && (
          <>
            <SizeChoice draft={shown} disabled={running} />
            {running ? (
              <div className="flex min-w-0 flex-wrap items-center gap-2">
                <Progress projectId={project.id} step={run.step} />
              </div>
            ) : (
              <NextStep draft={shown} changed={changed} />
            )}
          </>
        )}
      </div>
      {shown && <Reasons draft={shown} />}
    </div>
  );
}
