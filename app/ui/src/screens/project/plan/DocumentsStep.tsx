import { useRef, useState } from "react";
import type { PlanDraft, Project, Roadmap, WrittenDocuments } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { Segmented } from "@/components/Segmented";
import { Tabs } from "@/components/Tabs";
import { formatEstimate } from "@/lib/format";
import { useApprovePlan, useHealth, usePlanDocuments, usePlanningRun, useWriteRoadmap } from "@/queries/hooks";
import { editKey, usePlanning } from "@/stores/planning";
import { documentModes, DocumentView, type DocumentMode } from "./DocumentView";
import { EditRoadmap } from "./EditRoadmap";
import { PlanBudget } from "./PlanBudget";
import { Progress, RunError, StepTitle, useFocusAfterRun, useProgressText } from "./Progress";
import { RoadmapView } from "./RoadmapView";
import { BranchPicker } from "../BranchPicker";
import { useTrustFirst } from "./useTrustFirst";

/** The milestones, or why there are none. */
function RoadmapPart({ draft, plan }: { draft: PlanDraft; plan: WrittenDocuments }) {
  const run = usePlanningRun(draft.project_id);
  const large = draft.size === "large";
  if (run?.status === "pending" && run.step === "roadmap") {
    return <p className="text-fg2">The roadmap is being written{large && " from the documents"}.</p>;
  }
  // A roadmap that belongs to an earlier request or another size does not count.
  if (!draft.roadmap_at) return <p className="text-fg2">There is no roadmap yet.</p>;
  if (plan.roadmap && plan.roadmap_version != null && !draft.approved_at && run?.status !== "pending") {
    return <EditRoadmap draft={draft} roadmap={plan.roadmap} version={plan.roadmap_version} open={!large} />;
  }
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

/** The plan's documents with changes the user has not saved. Only a large plan has documents. */
function useUnsaved(draft: PlanDraft, plan: WrittenDocuments): string[] {
  const projectId = draft.project_id;
  const edits = usePlanning((s) => s.edits);
  if (draft.size !== "large") return [];
  return plan.documents.filter((d) => edits[editKey(projectId, d.kind)]).map((d) => d.name);
}

interface ApproveProps {
  project: Project;
  draft: PlanDraft;
  plan: WrittenDocuments;
  /** The roadmap's version as it is now. */
  version: number;
  /** The roadmap is on the screen. */
  visible: boolean;
}

/** The buttons that turn the plan into tasks, and why they cannot be used. */
function Approve({ project, draft, plan, version, visible }: ApproveProps) {
  const approve = useApprovePlan(draft.project_id);
  const { withTrust, dialog } = useTrustFirst(project);
  const unsaved = useUnsaved(draft, plan);
  // Another program can change the file at any time. What was not looked at is not approved.
  const [seen, setSeen] = useState(version);
  if (visible && seen !== version) setSeen(version);
  const unseen = seen !== version;
  const disabled = unseen || unsaved.length > 0 || approve.isPending || approve.isSuccess;
  return (
    <>
      {approve.error && !approve.isPending && <ErrorState title="The plan was not approved" error={approve.error} />}
      {unsaved.length > 0 && (
        <p>
          {unsaved.join(" and ")} {unsaved.length === 1 ? "has" : "have"} changes that are not saved.
        </p>
      )}
      <BranchPicker project={project} request={draft.request} />
      {unseen && <p role="status">The roadmap has changed. Look at it again before you approve it.</p>}
      <Button
        variant="primary"
        disabled={disabled}
        onClick={() => withTrust(() => approve.mutate({ version, start: true }))}
      >
        Approve and start
      </Button>
      {/* A project that is worked on takes the new tasks by itself. */}
      {project.status !== "running" && (
        <Button disabled={disabled} onClick={() => approve.mutate({ version, start: false })}>
          Approve only
        </Button>
      )}
      {dialog}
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
function BeforeApproval({ project, draft, plan, visible }: Omit<ApproveProps, "version">) {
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
  const back = useRef<HTMLButtonElement>(null);
  useFocusAfterRun(running, back);
  const write = large ? "Write the roadmap" : "Draft the tasks";
  return (
    <Section title="Before you approve">
      <p role="status" className="sr-only">
        {running && progress}
      </p>
      {roadmap && !running && <Totals roadmap={roadmap} />}
      {roadmap && !running && <PlanBudget project={project} roadmap={roadmap} />}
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
          <Approve
            key={draft.roadmap_at}
            project={project}
            draft={draft}
            plan={plan}
            version={plan.roadmap_version}
            visible={visible}
          />
        )}
        <Button ref={back} variant="quiet" onClick={() => showView(projectId, hasQuestions ? "questions" : "request")}>
          {hasQuestions ? "Back to questions" : "Back to the request"}
        </Button>
      </div>
    </Section>
  );
}

interface PlanTabsProps {
  draft: PlanDraft;
  plan: WrittenDocuments;
  tab: string;
  onTab: (tab: string) => void;
}

function PlanTabs({ draft, plan, tab, onTab }: PlanTabsProps) {
  const [mode, setMode] = useState<DocumentMode>("preview");
  return (
    <Tabs
      label="The plan"
      value={tab}
      onValueChange={(next) => {
        onTab(next);
        setMode("preview");
      }}
      action={tab !== "roadmap" && <Segmented label="Show" options={documentModes} value={mode} onChange={setMode} />}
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
export function DocumentsStep({ project, draft }: { project: Project; draft: PlanDraft }) {
  const plan = usePlanDocuments(draft.project_id);
  const [tab, setTab] = useState("prd");
  // When only reading it again failed, the plan and an open editor stay.
  if (!plan.data) {
    if (!plan.isError) return <LoadingState as="split" label="Loading the documents" rows={6} />;
    return <ErrorState title="Could not load the documents" error={plan.error} onRetry={() => plan.refetch()} />;
  }
  return (
    <div className="cols grid-cols-[minmax(0,1fr)_280px] gap-10">
      <div className="min-w-0">
        {draft.size === "large" ? (
          <>
            <StepTitle className="sr-only">The plan</StepTitle>
            <PlanTabs draft={draft} plan={plan.data} tab={tab} onTab={setTab} />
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
        <BeforeApproval
          project={project}
          draft={draft}
          plan={plan.data}
          visible={draft.size !== "large" || tab === "roadmap"}
        />
      )}
    </div>
  );
}
