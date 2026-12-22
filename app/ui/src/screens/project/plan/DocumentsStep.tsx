import { useState } from "react";
import type { PlanDraft, Roadmap, WrittenDocuments } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { Segmented } from "@/components/Segmented";
import { Tabs } from "@/components/Tabs";
import { formatEstimate } from "@/lib/format";
import { useApprovePlan, useHealth, usePlanDocuments, usePlanningRun, useWriteRoadmap } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { DocumentView, type DocumentMode } from "./DocumentView";
import { Progress, RunError, StepTitle, useProgressText } from "./Progress";
import { RoadmapView } from "./RoadmapView";

const modes: { value: DocumentMode; label: string }[] = [
  { value: "preview", label: "Preview" },
  { value: "edit", label: "Edit" },
  { value: "history", label: "History" },
];

/** The milestones, or why there are none. */
function RoadmapPart({ draft, plan }: { draft: PlanDraft; plan: WrittenDocuments }) {
  const run = usePlanningRun(draft.project_id);
  const large = draft.size === "large";
  if (run?.status === "pending" && run.step === "roadmap") {
    return <p className="text-fg2">The roadmap is being written{large && " from the documents"}.</p>;
  }
  // A roadmap that belongs to an earlier request or another size does not count.
  if (!draft.roadmap_at) return <p className="text-fg2">There is no roadmap yet.</p>;
  if (plan.roadmap) return <RoadmapView roadmap={plan.roadmap} open={!large} />;
  if (plan.roadmap_problems.length === 0) return <p className="text-fg2">There is no roadmap yet.</p>;
  return (
    <div role="alert">
      <p>The file roadmap.json cannot be used:</p>
      <ul>
        {plan.roadmap_problems.map((problem, i) => (
          <li key={i} className="li [overflow-wrap:anywhere]">
            {problem}
          </li>
        ))}
      </ul>
    </div>
  );
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="li">
      <dt className="flex-1">{label}</dt>
      <dd>{value}</dd>
    </div>
  );
}

/** Files of the project with changes the user has not saved. */
function useUnsaved(projectId: string, plan: WrittenDocuments): string[] {
  const edits = usePlanning((s) => s.edits);
  return plan.documents.filter((d) => edits[`${projectId}/${d.kind}`]).map((d) => d.name);
}

/** The button that turns the plan into tasks, and why it cannot be used. */
function Approve({ projectId, plan, version }: { projectId: string; plan: WrittenDocuments; version: number }) {
  const approve = useApprovePlan(projectId);
  const unsaved = useUnsaved(projectId, plan);
  return (
    <>
      {approve.error && !approve.isPending && <ErrorState title="The plan was not approved" error={approve.error} />}
      {unsaved.length > 0 && (
        <p>
          {unsaved.join(" and ")} {unsaved.length === 1 ? "has" : "have"} changes that are not saved.
        </p>
      )}
      <Button
        variant="primary"
        disabled={unsaved.length > 0 || approve.isPending || approve.isSuccess}
        onClick={() => approve.mutate(version)}
      >
        Approve the plan
      </Button>
    </>
  );
}

function Totals({ roadmap }: { roadmap: Roadmap }) {
  return (
    <dl>
      <Row label="Tasks" value={String(roadmap.milestones.reduce((n, m) => n + m.tasks.length, 0))} />
      <Row label="Estimate" value={`about ${formatEstimate(roadmap.token_estimate)}`} />
    </dl>
  );
}

/** Next to the documents of an approved plan: they can be read and edited, but not planned again. */
function AlreadyApproved({ projectId }: { projectId: string }) {
  const showView = usePlanning((s) => s.showView);
  return (
    <Section title="Plan approved">
      <div className="flex min-w-0 flex-col gap-2 pt-4">
        <p className="text-fg2">A change to a document does not change the tasks.</p>
        <Button variant="quiet" onClick={() => showView(projectId, "approved")}>
          Back to the tasks
        </Button>
      </div>
    </Section>
  );
}

/** What the plan comes to, and what is left to do before it can be approved. */
function BeforeApproval({ draft, plan }: { draft: PlanDraft; plan: WrittenDocuments }) {
  const projectId = draft.project_id;
  const claudeMissing = useHealth().data?.claude.found === false;
  const writeRoadmap = useWriteRoadmap(projectId);
  const showView = usePlanning((s) => s.showView);
  const run = usePlanningRun(projectId);
  const running = run?.status === "pending";
  const progress = useProgressText(projectId, run?.step ?? "roadmap");
  const roadmap = draft.roadmap_at ? plan.roadmap : null;
  const old = plan.documents.some((d) => d.updated_at > (draft.roadmap_at ?? Infinity));
  const large = draft.size === "large";
  const hasQuestions = large && Boolean(draft.questions?.length);
  const write = large ? "Write the roadmap" : "Draft the tasks";
  return (
    <Section title="Before you approve">
      <p role="status" className="sr-only">
        {running && progress}
      </p>
      {roadmap && !running && <Totals roadmap={roadmap} />}
      <div className="flex min-w-0 flex-col gap-2 pt-4">
        {running && <Progress projectId={projectId} step={run.step} />}
        <RunError projectId={projectId} />
        {!running && old && <p>The documents changed after the roadmap was written.</p>}
        {!running && (old || !roadmap) && (
          <Button variant="primary" disabled={claudeMissing} onClick={() => writeRoadmap.mutate(undefined)}>
            {draft.roadmap_at ? `${write} again` : write}
          </Button>
        )}
        {!running && roadmap && !old && plan.roadmap_version != null && (
          <Approve projectId={projectId} plan={plan} version={plan.roadmap_version} />
        )}
        <Button variant="quiet" onClick={() => showView(projectId, hasQuestions ? "questions" : "request")}>
          {hasQuestions ? "Back to questions" : "Back to the request"}
        </Button>
      </div>
    </Section>
  );
}

function PlanTabs({ draft, plan }: { draft: PlanDraft; plan: WrittenDocuments }) {
  const [tab, setTab] = useState("prd");
  const [mode, setMode] = useState<DocumentMode>("preview");
  return (
    <Tabs
      label="The plan"
      value={tab}
      onValueChange={(next) => {
        setTab(next);
        setMode("preview");
      }}
      action={tab !== "roadmap" && <Segmented label="Show" options={modes} value={mode} onChange={setMode} />}
      items={[
        ...plan.documents.map((document) => ({
          value: document.kind,
          label: document.name,
          content: <DocumentView projectId={draft.project_id} document={document} mode={mode} />,
        })),
        { value: "roadmap", label: "Roadmap", content: <RoadmapPart draft={draft} plan={plan} /> },
      ]}
    />
  );
}

/** The written plan: the documents of a large one to read and change, and its milestones and tasks. */
export function DocumentsStep({ draft }: { draft: PlanDraft }) {
  const plan = usePlanDocuments(draft.project_id);
  if (plan.isError) {
    return <ErrorState title="Could not load the documents" error={plan.error} onRetry={() => plan.refetch()} />;
  }
  if (!plan.data) return <LoadingState label="Loading the documents" rows={6} />;
  return (
    <div className="cols grid-cols-[minmax(0,1fr)_280px] gap-10">
      <div className="min-w-0">
        {draft.size === "large" ? (
          <>
            <StepTitle className="sr-only">The plan</StepTitle>
            <PlanTabs draft={draft} plan={plan.data} />
          </>
        ) : (
          <div className="flex min-w-0 flex-col gap-4">
            <StepTitle>The tasks</StepTitle>
            <RoadmapPart draft={draft} plan={plan.data} />
          </div>
        )}
      </div>
      {draft.approved_at ? (
        <AlreadyApproved projectId={draft.project_id} />
      ) : (
        <BeforeApproval draft={draft} plan={plan.data} />
      )}
    </div>
  );
}
