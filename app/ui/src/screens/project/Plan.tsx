import { useEffect } from "react";
import type { PlanDraft, Project } from "@/bindings";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { usePlanDraft } from "@/queries/hooks";
import { usePlanning, type PlanView } from "@/stores/planning";
import { ApprovedStep } from "./plan/ApprovedStep";
import { DocumentsStep } from "./plan/DocumentsStep";
import { QuestionsStep } from "./plan/QuestionsStep";
import { RequestStep } from "./plan/RequestStep";

/** The part to show: the one the user chose, as long as it has something to show. */
function currentView(draft: PlanDraft | null, chosen: PlanView | undefined): PlanView {
  if (!draft || chosen === "request") return "request";
  if (draft.approved_at) return chosen === "documents" && draft.size === "large" ? "documents" : "approved";
  if (draft.size !== "large") return draft.roadmap_at ? "documents" : "request";
  if (draft.documents_at && chosen !== "questions") return "documents";
  return draft.questions?.length ? "questions" : "request";
}

/** The Plan tab: the request and its size, the questions about it, the written plan, and its tasks. */
export function Plan({ project }: { project: Project }) {
  const draft = usePlanDraft(project.id);
  const chosen = usePlanning((s) => s.views[project.id]);
  const setOpen = usePlanning((s) => s.setOpen);
  useEffect(() => {
    setOpen(project.id);
    return () => setOpen(null);
  }, [project.id, setOpen]);
  if (draft.data === undefined) {
    if (!draft.isError) return <LoadingState as="form" label="Loading the plan" rows={5} />;
    return <ErrorState title="Could not load the plan" error={draft.error} onRetry={() => draft.refetch()} />;
  }
  const view = currentView(draft.data, chosen);
  if (draft.data && view === "questions") return <QuestionsStep draft={draft.data} />;
  if (draft.data && view === "documents") return <DocumentsStep project={project} draft={draft.data} />;
  if (draft.data && view === "approved") return <ApprovedStep project={project} draft={draft.data} />;
  return <RequestStep project={project} draft={draft.data} />;
}
