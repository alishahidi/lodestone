import type { Task } from "@/bindings";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Markdown } from "@/components/Markdown";
import { isActive, isAnswer } from "@/lib/tasks";
import { useResearch } from "@/queries/hooks";
import { ResearchView } from "../research/ResearchView";

/** What a research task found out: its document, or what is there before it is one. A question has only its answer. */
export function Result({ task, found }: { task: Task; found: string | null }) {
  const research = useResearch(task.project_id);
  if (task.status === "done" && isAnswer(task) && found) return <Markdown text={found} />;
  if (task.status === "done") {
    const own = research.data?.find((f) => f.task_id === task.id);
    if (own) {
      return (
        <>
          <OldData title="Could not load it again" query={research} />
          <ResearchView projectId={task.project_id} found={own} />
        </>
      );
    }
    // A list without it can be the one from before the task was done.
    if (research.isError) {
      return <ErrorState title="Could not load the result" error={research.error} onRetry={() => void research.refetch()} />;
    }
    if (!research.data || research.isFetching) return <LoadingState label="Loading the result" rows={6} />;
    return <p className="text-fg2">This task has no result.</p>;
  }
  if (!found) return <p className="text-fg2">{isActive(task) ? "Nothing is found out yet." : "This task has no result yet."}</p>;
  const note =
    task.status === "verifying"
      ? "This is reviewed now."
      : isActive(task)
        ? "This is the result before. It is looked into again."
        : task.status === "skipped"
          ? "The task was skipped, so later tasks do not read this."
          : isAnswer(task)
            ? "This is the answer until now."
            : "This is not accepted yet, so later tasks do not read it. Mark the task as done to keep it as it is.";
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <p className="text-fg2">{note}</p>
      <Markdown text={found} />
    </div>
  );
}
