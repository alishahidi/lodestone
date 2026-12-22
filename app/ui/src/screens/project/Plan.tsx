import type { PlanDraft, Project } from "@/bindings";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { usePlanDraft } from "@/queries/hooks";
import { usePlanning, type PlanView } from "@/stores/planning";
import { QuestionsStep } from "./plan/QuestionsStep";
import { RequestStep } from "./plan/RequestStep";

/** The part to show: the one the user chose, as long as it has something to show. */
function currentView(draft: PlanDraft | null, chosen: PlanView | undefined): PlanView {
  const hasQuestions = draft?.size === "large" && Boolean(draft.questions?.length);
  return hasQuestions && chosen !== "request" ? "questions" : "request";
}

/** The Plan tab: the request and its size, then the questions about it. */
export function Plan({ project }: { project: Project }) {
  const draft = usePlanDraft(project.id);
  const chosen = usePlanning((s) => s.views[project.id]);
  if (draft.isError) {
    return <ErrorState title="Could not load the plan" error={draft.error} onRetry={() => draft.refetch()} />;
  }
  if (draft.data === undefined) return <LoadingState label="Loading the plan" rows={5} />;
  if (currentView(draft.data, chosen) === "questions") {
    return <QuestionsStep project={project} questions={draft.data?.questions ?? []} />;
  }
  return <RequestStep project={project} draft={draft.data} />;
}
