import type { Project } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { taskPath } from "@/lib/tasks";
import { useBoard } from "@/queries/hooks";
import { OpenTask } from "../task/OpenTask";
import { Columns } from "./Columns";

/** The project's tasks in columns, one for each status. It follows the work as it goes. */
export function Board({ project }: { project: Project }) {
  const board = useBoard(project.id);
  if (board.isError && !board.data) {
    return <ErrorState title="Could not load the board" error={board.error} onRetry={() => board.refetch()} />;
  }
  if (!board.data) return <LoadingState as="board" label="Loading the board" rows={8} />;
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
  return (
    <>
      <Columns boards={[{ project, board: board.data }]} pathOf={taskPath} />
      <OpenTask tasks={board.data.tasks} path={`/p/${project.id}/board`} />
    </>
  );
}
