import { useNavigate, useSearchParams } from "react-router";
import type { Project } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { taskPath } from "@/lib/tasks";
import { useBoard } from "@/queries/hooks";
import { TaskDrawer } from "../task/TaskDrawer";
import { Columns } from "./Columns";

/** The project's tasks in columns, one for each status. It follows the work as it goes. */
export function Board({ project }: { project: Project }) {
  const board = useBoard(project.id);
  const [params] = useSearchParams();
  const navigate = useNavigate();
  if (board.isError && !board.data) {
    return <ErrorState title="Could not load the board" error={board.error} onRetry={() => board.refetch()} />;
  }
  if (!board.data) return <LoadingState label="Loading the board" rows={8} />;
  if (board.data.tasks.length === 0) {
    return (
      <EmptyState
        text="No tasks yet. Describe a change and Lodestone splits it into tasks."
        action={
          <LinkButton variant="primary" to={`/p/${project.id}`}>
            Describe a change
          </LinkButton>
        }
      />
    );
  }
  const open = board.data.tasks.find((t) => t.id === params.get("task"));
  return (
    <>
      <Columns boards={[{ project, board: board.data }]} pathOf={taskPath} />
      {open && (
        <TaskDrawer key={open.id} task={open} all={board.data.tasks} onClose={() => navigate(`/p/${project.id}/board`, { replace: true })} />
      )}
    </>
  );
}
