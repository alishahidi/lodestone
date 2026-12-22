import type { ApprovedMilestone, PlanDraft } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { MarkdownLine } from "@/components/Markdown";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { useApprovedPlan } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { StepTitle } from "./Progress";

function Milestone({ number, plan }: { number: number; plan: ApprovedMilestone }) {
  return (
    <Section title={`Milestone ${number}: ${plan.milestone.title}`}>
      <ul>
        {plan.tasks.map((task) => (
          <li key={task.id} className="li">
            <b className="min-w-16 shrink-0">{task.key}</b>
            <span className="min-w-0 flex-1 [overflow-wrap:anywhere]">
              <MarkdownLine text={task.title} />
            </span>
            <StatusLabel status={task.status} />
          </li>
        ))}
      </ul>
    </Section>
  );
}

function Milestones({ projectId }: { projectId: string }) {
  const plan = useApprovedPlan(projectId);
  if (!plan.data) {
    if (!plan.isError) return <LoadingState label="Loading the tasks" rows={6} />;
    return <ErrorState title="Could not load the tasks" error={plan.error} onRetry={() => plan.refetch()} />;
  }
  return plan.data.map((m, i) => <Milestone key={m.milestone.id} number={i + 1} plan={m} />);
}

/** The approved plan: its tasks with their keys. */
export function ApprovedStep({ draft }: { draft: PlanDraft }) {
  const showView = usePlanning((s) => s.showView);
  const show = (view: "documents" | "request") => () => showView(draft.project_id, view);
  return (
    <div className="flex max-w-[800px] min-w-0 flex-col gap-6">
      <div className="flex min-w-0 flex-col gap-2">
        <StatusLabel status="done">Plan approved</StatusLabel>
        <StepTitle className="text-2xl">Your tasks are saved</StepTitle>
        <p className="text-fg2">They belong to this project now. Lodestone cannot run them yet.</p>
      </div>
      <Milestones projectId={draft.project_id} />
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        {draft.size === "large" && <Button onClick={show("documents")}>Read the documents</Button>}
        <Button variant="quiet" onClick={show("request")}>
          Plan another request
        </Button>
      </div>
    </div>
  );
}
