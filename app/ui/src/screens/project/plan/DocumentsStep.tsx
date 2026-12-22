import { useState } from "react";
import type { PlanDraft, WrittenDocuments } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { Segmented } from "@/components/Segmented";
import { Tabs } from "@/components/Tabs";
import { formatEstimate } from "@/lib/format";
import { useHealth, usePlanDocuments, usePlanningRun, useWriteRoadmap } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { DocumentView, type DocumentMode } from "./DocumentView";
import { Progress, RunError, StepTitle, useProgressText } from "./Progress";
import { RoadmapView } from "./RoadmapView";

const modes: { value: DocumentMode; label: string }[] = [
  { value: "preview", label: "Preview" },
  { value: "edit", label: "Edit" },
  { value: "history", label: "History" },
];

/** The roadmap's tab: the milestones, or why there are none. */
function RoadmapTab({ plan, writing }: { plan: WrittenDocuments; writing: boolean }) {
  if (writing) return <p className="text-fg2">The roadmap is being written from the documents.</p>;
  if (plan.roadmap) return <RoadmapView roadmap={plan.roadmap} />;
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

/** What the plan comes to, and what is left to do before it can be approved. */
function BeforeApproval({ draft, plan }: { draft: PlanDraft; plan: WrittenDocuments }) {
  const projectId = draft.project_id;
  const claudeMissing = useHealth().data?.claude.found === false;
  const writeRoadmap = useWriteRoadmap(projectId);
  const showView = usePlanning((s) => s.showView);
  const run = usePlanningRun(projectId);
  const running = run?.status === "pending";
  const progress = useProgressText(projectId, run?.step ?? "roadmap");
  // A roadmap that belongs to an earlier request does not count.
  const roadmap = draft.roadmap_at ? plan.roadmap : null;
  const old = plan.documents.some((d) => d.updated_at > (draft.roadmap_at ?? Infinity));
  const hasQuestions = Boolean(draft.questions?.length);
  return (
    <Section title="Before you approve">
      <p role="status" className="sr-only">
        {running && progress}
      </p>
      {roadmap && !running && (
        <dl>
          <Row label="Tasks" value={String(roadmap.milestones.reduce((n, m) => n + m.tasks.length, 0))} />
          <Row label="Estimate" value={`about ${formatEstimate(roadmap.token_estimate)}`} />
        </dl>
      )}
      <div className="flex min-w-0 flex-col gap-2 pt-4">
        {running && <Progress projectId={projectId} step={run.step} />}
        <RunError projectId={projectId} />
        {!running && old && <p>The documents changed after the roadmap was written.</p>}
        {!running && (old || !roadmap) && (
          <Button variant="primary" disabled={claudeMissing} onClick={() => writeRoadmap.mutate(undefined)}>
            {draft.roadmap_at ? "Write the roadmap again" : "Write the roadmap"}
          </Button>
        )}
        {!running && roadmap && !old && (
          <p className="text-fg2">Lodestone cannot start the work yet. Your plan is kept.</p>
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
  const run = usePlanningRun(draft.project_id);
  const writing = run?.status === "pending" && run.step === "roadmap";
  const current: WrittenDocuments = draft.roadmap_at ? plan : { ...plan, roadmap: null, roadmap_problems: [] };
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
        { value: "roadmap", label: "Roadmap", content: <RoadmapTab plan={current} writing={writing} /> },
      ]}
    />
  );
}

/** The written plan: its documents to read and change, and the roadmap made from them. */
export function DocumentsStep({ draft }: { draft: PlanDraft }) {
  const plan = usePlanDocuments(draft.project_id);
  if (plan.isError) {
    return <ErrorState title="Could not load the documents" error={plan.error} onRetry={() => plan.refetch()} />;
  }
  if (!plan.data) return <LoadingState label="Loading the documents" rows={6} />;
  return (
    <div className="cols grid-cols-[minmax(0,1fr)_280px] gap-10">
      <div className="min-w-0">
        <StepTitle className="sr-only">The plan</StepTitle>
        <PlanTabs draft={draft} plan={plan.data} />
      </div>
      <BeforeApproval draft={draft} plan={plan.data} />
    </div>
  );
}
