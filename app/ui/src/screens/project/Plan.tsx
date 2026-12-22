import { useEffect, useRef } from "react";
import { useLocation } from "react-router";
import type { JobSize, PlanDraft, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { errorMessage, isAppError } from "@/lib/errors";
import { formatEstimate } from "@/lib/format";
import { useCancelPlanning, useHealth, usePlanDraft, useSetPlanSize, useSizeRequest, useSizing } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { RequestBox } from "./RequestBox";

const sizes: { size: JobSize; label: string; what: string }[] = [
  { size: "small", label: "Small", what: "One task, runs now" },
  { size: "medium", label: "Medium", what: "3 to 8 tasks, then you approve" },
  { size: "large", label: "Large", what: "Questions, documents and a roadmap, then you approve" },
];

/** What Lodestone answered, and the size to plan for, which the user can change. */
function SizeChoice({ draft }: { draft: PlanDraft }) {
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
            <input type="radio" name="size" checked={chosen === size} onChange={() => setSize.mutate(size)} />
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

/** Mounted only while a request is sized, so "Stopping" is forgotten when it ends. */
function CancelSizing({ projectId }: { projectId: string }) {
  const cancel = useCancelPlanning(projectId);
  const stopping = cancel.isPending || cancel.isSuccess;
  return (
    <Button className="ml-auto" disabled={stopping} onClick={() => cancel.mutate()}>
      {stopping ? "Stopping" : "Cancel"}
    </Button>
  );
}

/** What Claude Code is doing with the request. */
function progress(attempt: number): string {
  return attempt > 1 ? "The first answer could not be used. Asking once more" : "Reading the project to size this";
}

/** A project's request: written, sized by Claude Code, and the size the user wants. */
function Request({ project, draft }: { project: Project; draft: PlanDraft | null }) {
  const box = useRef<HTMLTextAreaElement>(null);
  const cameFromComposer = (useLocation().state as { sizing?: boolean } | null)?.sizing === true;
  const claudeMissing = useHealth().data?.claude.found === false;
  const sizing = useSizing(project.id);
  const sizeRequest = useSizeRequest(project.id);
  const attempt = usePlanning((s) => s.attempts[project.id] ?? 1);
  const written = usePlanning((s) => s.texts[project.id]);
  const setText = usePlanning((s) => s.setText);

  const running = sizing?.status === "pending";
  const text = written ?? draft?.request ?? "";
  const changed = text.trim() !== (draft?.request ?? "");
  const failed = sizing?.status === "error" && !(isAppError(sizing.error) && sizing.error.code === "cancelled");
  const shown = running ? null : draft;

  // The button that had the focus is gone once sizing starts or stops. The box is always there.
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
          {running && (
            <>
              <StatusLabel status="in_progress" className="whitespace-normal">
                {progress(attempt)}
              </StatusLabel>
              <CancelSizing projectId={project.id} />
            </>
          )}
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
          {running ? progress(attempt) : draft && `Sized as ${draft.answer.size}`}
        </p>
        {failed && <ErrorState title="Could not size this request" error={sizing.error} />}
        {shown && (
          <>
            <SizeChoice draft={shown} />
            <p className="text-fg2">Lodestone cannot plan the work itself yet. Your request and its size are kept.</p>
          </>
        )}
      </div>
      {shown && <Reasons draft={shown} />}
    </div>
  );
}

/** The Plan tab. So far: the request and its size. */
export function Plan({ project }: { project: Project }) {
  const draft = usePlanDraft(project.id);
  if (draft.isError) {
    return <ErrorState title="Could not load the plan" error={draft.error} onRetry={() => draft.refetch()} />;
  }
  if (draft.data === undefined) return <LoadingState label="Loading the plan" rows={5} />;
  return <Request project={project} draft={draft.data} />;
}
