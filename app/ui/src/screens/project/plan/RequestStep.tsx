import { useEffect, useRef } from "react";
import { useLocation, useNavigate } from "react-router";
import { requestPath } from "@/lib/walks";
import type { JobSize, PlanDraft, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Section } from "@/components/Section";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { formatEstimate } from "@/lib/format";
import {
  useAskQuestions,
  useHealth,
  usePlanningRun,
  useRunNow,
  useSetPlanSize,
  useSizeRequest,
  useWritePlan,
  useWriteRoadmap,
} from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { RequestBox } from "../RequestBox";
import { Ways } from "../Ways";
import { Progress, RunError, useFocusAfterRun, useProgressText } from "./Progress";
import { useTrustFirst } from "./useTrustFirst";

const sizes: { size: JobSize; label: string; what: string }[] = [
  { size: "small", label: "Small", what: "One task, runs now" },
  { size: "medium", label: "Medium", what: "3 to 8 tasks, then you approve" },
  { size: "large", label: "Large", what: "Questions, documents and a roadmap, then you approve" },
];

/** What Lodestone answered, and the size to plan for, which the user can change. */
function SizeChoice({ draft, disabled }: { draft: PlanDraft; disabled: boolean }) {
  const setSize = useSetPlanSize(draft.project_id);
  const chosen = draft.size;
  return (
    <Section
      title={`Lodestone sizes this as ${draft.answer.size}`}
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

interface AfterSize {
  project: Project;
  draft: PlanDraft;
  changed: boolean;
  running: boolean;
}

/** After the size of a small or medium request: its tasks, without questions and documents. A small one can run at once. */
function DraftTasks({ project, draft, changed, running }: AfterSize) {
  const claudeMissing = useHealth().data?.claude.found === false;
  const write = useWriteRoadmap(draft.project_id);
  const runNow = useRunNow(draft.project_id);
  const { withTrust, dialog } = useTrustFirst(project);
  const showView = usePlanning((s) => s.showView);
  const ready = Boolean(draft.roadmap_at);
  if (running && !ready) return null;
  const small = draft.size === "small";
  const disabled = changed || (claudeMissing && !ready);
  if (small && !ready) {
    return (
      <div className="flex min-w-0 flex-wrap items-center justify-end gap-2">
        <Button variant="quiet" disabled={disabled} onClick={() => write.mutate(undefined)}>
          Draft the task first
        </Button>
        <Button variant="primary" disabled={disabled} onClick={() => withTrust(() => runNow.mutate(undefined))}>
          Run it now
        </Button>
        {dialog}
      </div>
    );
  }
  const tasks = small ? "task" : "tasks";
  return (
    <Button
      variant="primary"
      className="self-end"
      disabled={disabled}
      onClick={() => (ready ? showView(draft.project_id, "documents") : write.mutate(undefined))}
    >
      {ready ? `Continue to the ${tasks}` : `Draft the ${tasks}`}
    </Button>
  );
}

/** What comes after the size of a large request: the questions, or the plan when there are none. */
function NextStep({ draft, changed, running }: { draft: PlanDraft; changed: boolean; running: boolean }) {
  const claudeMissing = useHealth().data?.claude.found === false;
  const ask = useAskQuestions(draft.project_id);
  const writePlan = useWritePlan(draft.project_id);
  const showView = usePlanning((s) => s.showView);
  const clear = draft.questions?.length === 0;
  // Going to something that is there already needs no run.
  const ready = clear ? Boolean(draft.documents_at) : Boolean(draft.questions);
  if (running && !ready) return null;
  const run = clear ? writePlan : ask;
  const label = clear ? (ready ? "Continue to the plan" : "Write the plan") : "Continue to questions";
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-4">
      {clear && <p className="text-fg2">Nothing is unclear, so there are no questions.</p>}
      <Button
        variant="primary"
        className="ml-auto"
        disabled={changed || (claudeMissing && !ready)}
        onClick={() => (ready ? showView(draft.project_id, clear ? "documents" : "questions") : run.mutate(undefined))}
      >
        {label}
      </Button>
    </div>
  );
}

/** A project's request: written, sized by Claude Code, and the size the user wants. */
export function RequestStep({ project, draft: last }: { project: Project; draft: PlanDraft | null }) {
  // An approved plan is finished: this is the place for the next request.
  const approved = Boolean(last?.approved_at);
  const draft = approved ? null : last;
  const box = useRef<HTMLTextAreaElement>(null);
  const navigate = useNavigate();
  const cameFromComposer = (useLocation().state as { sizing?: boolean } | null)?.sizing === true;
  const run = usePlanningRun(project.id);
  const sizeRequest = useSizeRequest(project.id);
  const written = usePlanning((s) => s.texts[project.id]);
  const setText = usePlanning((s) => s.setText);
  const showView = usePlanning((s) => s.showView);
  // "Back" on the next step opened this one, and is gone now.
  const cameBack = usePlanning((s) => s.views[project.id] === "request");

  const running = run?.status === "pending";
  const sizing = running && run.step === "size";
  const progress = useProgressText(project.id, run?.step ?? "size");
  const text = written ?? draft?.request ?? "";
  const changed = text.trim() !== (draft?.request ?? "");
  const shown = sizing ? null : draft;

  // The button that had the focus is gone once a run starts or stops. The box is always there.
  useEffect(() => {
    if (cameFromComposer || cameBack) box.current?.focus();
  }, [cameFromComposer, cameBack]);
  const start = (request: string, onPlanned: () => void) => {
    box.current?.focus();
    sizeRequest.mutate(request, { onSuccess: onPlanned });
  };
  useFocusAfterRun(running, box);

  return (
    <div className="cols grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)] gap-10">
      <div className="flex min-w-0 flex-col gap-4">
        <RequestBox project={project} text={text} onChange={(t) => setText(project.id, t)} readOnly={running} inputRef={box}>
          {sizing && <Progress projectId={project.id} step="size" />}
          {!running && (changed || !draft) && (
            <Ways
              project={project}
              text={text}
              planLabel={draft ? "Size again" : "Size this request"}
              planNote={draft ? "The request changed after it was sized." : undefined}
              disabled={false}
              onPlan={start}
              onBegun={(view, isStill) => void (isStill && navigate(requestPath(view)))}
              onText={(t) => setText(project.id, t)}
            />
          )}
        </RequestBox>
        {/* Always there, because a screen reader only reads changes of a region it already knows. */}
        <p role="status" className="sr-only">
          {running ? progress : draft && `Sized as ${draft.answer.size}`}
        </p>
        <RunError projectId={project.id} />
        {shown && (
          <>
            <SizeChoice draft={shown} disabled={running} />
            {running && (
              <div className="flex min-w-0 flex-wrap items-center gap-2">
                <Progress projectId={project.id} step={run.step} />
              </div>
            )}
            {shown.size === "large" ? (
              <NextStep draft={shown} changed={changed} running={running} />
            ) : (
              <DraftTasks project={project} draft={shown} changed={changed} running={running} />
            )}
          </>
        )}
        {approved && !running && (
          <Button variant="quiet" className="self-start" onClick={() => showView(project.id, "approved")}>
            Back to the approved plan
          </Button>
        )}
      </div>
      {shown && <Reasons draft={shown} />}
    </div>
  );
}
